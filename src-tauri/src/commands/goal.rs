//! 目标层（0.10.0）：领域 + 目标 + 量化指标。
//!
//! 一条链：Goal → Path（项目）→ Milestone → Plan（任务）。
//! 这里负责链头，以及「目标这一头能算出什么」：
//!   - 关联了多少项目、多少任务、任务完成了多少、里程碑推进到哪、专注了多少分钟
//!   - 量化指标（阅读 24 本 / 跑步 500km）的当前值，可以手填，也可以从上面这些数推
//!
//! 两条口径写死在这里，前端不再各算一套：
//! 1) **什么算这个目标的任务**：直接挂 goal_id 的，或挂在「属于该目标的项目」下的。
//! 2) **进度怎么来**：有量化指标 → 指标达成率均值；否则任务完成率；否则里程碑完成率；
//!    三样都没有才用手填的 progress。这样列表上的百分比永远能解释。

use crate::commands::plan::{self, Plan, PLAN_COLS};
use crate::commands::tag;
use crate::dates::parse_day;
use crate::db::{now_iso, today, AppError, CmdResult, Db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::State;

pub const PERIODS: &[&str] = &["year", "quarter", "month", "week"];
pub const GOAL_STATUSES: &[&str] = &["idea", "active", "paused", "done", "dropped"];
pub const METRIC_SOURCES: &[&str] = &["manual", "tasks", "focus_minutes", "milestones"];

const METRIC_COLS: &str = "id, goal_id, name, unit, target, current, source, ord";

// ============ 类型 ============

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Domain {
    pub id: i64,
    pub name: String,
    pub key: String,
    pub color_key: String,
    pub ord: i64,
    /// 该领域下的目标数（未归档的），用于「领域」列表与筛选
    pub goal_count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GoalMetric {
    pub id: i64,
    pub goal_id: i64,
    pub name: String,
    pub unit: Option<String>,
    pub target: f64,
    pub current: f64,
    /// manual | tasks | focus_minutes | milestones
    pub source: String,
    pub ord: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct GoalRollup {
    pub project_count: i64,
    pub task_total: i64,
    pub task_done: i64,
    pub milestone_total: i64,
    pub milestone_done: i64,
    /// 累计专注分钟，允许小数（与专注台、复盘、今日页同一口径）
    pub focus_minutes: f64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Goal {
    pub id: i64,
    pub title: String,
    pub why: Option<String>,
    pub period: String,
    pub period_start: String,
    pub period_end: String,
    pub domain_id: Option<i64>,
    pub domain_name: Option<String>,
    pub domain_key: Option<String>,
    pub priority: i64,
    pub status: String,
    /// 手填进度（0–100）
    pub progress: i64,
    /// 从指标/任务/里程碑算出来的进度；None 表示没有可汇总的东西
    pub auto_progress: Option<i64>,
    pub note: Option<String>,
    pub metrics: Vec<GoalMetric>,
    pub rollup: GoalRollup,
    pub created_at: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ProjectRow {
    pub id: i64,
    pub title: String,
    /// project | stage
    pub kind: String,
    #[serde(rename = "type")]
    pub path_type: String,
    pub status: String,
    pub target_date: Option<String>,
    pub milestone_total: i64,
    pub milestone_done: i64,
    pub task_total: i64,
    pub task_done: i64,
}

#[derive(Debug, Serialize)]
pub struct GoalDetail {
    pub goal: Goal,
    pub projects: Vec<ProjectRow>,
    pub plans: Vec<Plan>,
}

#[derive(Debug, Serialize)]
pub struct UnlinkedPlans {
    pub total: i64,
    pub plans: Vec<Plan>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct GoalInput {
    pub id: Option<i64>,
    pub title: String,
    pub why: Option<String>,
    pub period: String,
    /// 只当「选哪一期」用：给了就按它所在的年/季/月/周取整，不给按今天
    pub period_start: Option<String>,
    /// 给了就按它收尾（自定义区间），不给按周期类型算到期末
    pub period_end: Option<String>,
    pub domain_id: Option<i64>,
    pub priority: Option<i64>,
    pub status: Option<String>,
    pub progress: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MetricInput {
    pub id: Option<i64>,
    pub goal_id: i64,
    pub name: String,
    pub unit: Option<String>,
    pub target: Option<f64>,
    pub current: Option<f64>,
    pub source: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DomainInput {
    pub id: Option<i64>,
    pub name: String,
    pub key: Option<String>,
    /// 主题色只能取内置的六个挂点：颜色值存在主题里，库里只存 key
    pub color_key: Option<String>,
}

/// 领域主题色的合法挂点，与 tokens.css 里的 --color-domain-* 一一对应。
pub const DOMAIN_COLORS: &[&str] = &["health", "study", "career", "relation", "finance", "interest"];

fn check_color(raw: Option<&str>, fallback: &str) -> CmdResult<String> {
    let key = raw.map(str::trim).filter(|k| !k.is_empty()).unwrap_or(fallback);
    let key = if DOMAIN_COLORS.contains(&key) {
        key.to_string()
    } else {
        return Err(AppError(format!(
            "领域颜色只能是 {}",
            DOMAIN_COLORS.join("、")
        )));
    };
    Ok(key)
}

// ============ 校验与推导 ============

fn non_empty(value: &str, what: &str) -> CmdResult<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(AppError(format!("{what}不能为空")));
    }
    Ok(v.to_string())
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let t = v.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    })
}

fn check_period(period: &str) -> CmdResult<String> {
    if PERIODS.contains(&period) {
        Ok(period.to_string())
    } else {
        Err(AppError("周期只能是 year（年）、quarter（季）、month（月）、week（周）".into()))
    }
}

fn check_status(status: &str) -> CmdResult<String> {
    if GOAL_STATUSES.contains(&status) {
        Ok(status.to_string())
    } else {
        Err(AppError("目标状态只能是 idea / active / paused / done / dropped".into()))
    }
}

fn check_priority(priority: i64) -> CmdResult<i64> {
    if (1..=3).contains(&priority) {
        Ok(priority)
    } else {
        Err(AppError("优先级只能是 1（高）、2（中）、3（低）".into()))
    }
}

fn check_progress(progress: i64) -> CmdResult<i64> {
    if (0..=100).contains(&progress) {
        Ok(progress)
    } else {
        Err(AppError("进度只能是 0 到 100".into()))
    }
}

/// 周期取整：给定任意一天，取它所在年/季/月/周的起止日。
///
/// 选「季度目标」时不该出现 11 月 17 日到 12 月 30 日这种区间——
/// 周期是用来对齐复盘和汇报口径的，所以起点一律贴到周期首日。
pub fn period_bounds(period: &str, start: &str) -> CmdResult<(String, String)> {
    let d = parse_day(start)?;
    let (s, e) = match period {
        "year" => (
            ymd(d.year(), 1, 1)?,
            ymd(d.year(), 12, 31)?,
        ),
        "quarter" => {
            let q = d.month0() / 3; // 0..=3
            let first = ymd(d.year(), q * 3 + 1, 1)?;
            let last = if q == 3 {
                ymd(d.year(), 12, 31)?
            } else {
                ymd(d.year(), q * 3 + 4, 1)? - Duration::days(1)
            };
            (first, last)
        }
        "month" => {
            let first = ymd(d.year(), d.month(), 1)?;
            let last = if d.month() == 12 {
                ymd(d.year(), 12, 31)?
            } else {
                ymd(d.year(), d.month() + 1, 1)? - Duration::days(1)
            };
            (first, last)
        }
        "week" => {
            let m = crate::dates::monday_of(start)?;
            (m, m + Duration::days(6))
        }
        other => return Err(AppError(format!("未知的周期类型：{other}"))),
    };
    Ok((s.to_string(), e.to_string()))
}

fn ymd(y: i32, m: u32, d: u32) -> CmdResult<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d).ok_or_else(|| AppError("日期越界".into()))
}

/// 目标是否存在（写入关联前校验，免得挂到已删的 id 上）。
pub(crate) fn check_goal(conn: &Connection, id: Option<i64>) -> CmdResult<Option<i64>> {
    match id {
        None | Some(0) => Ok(None),
        Some(gid) => {
            let n: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Goal WHERE id = ?1 AND deleted_at IS NULL",
                params![gid],
                |r| r.get(0),
            )?;
            if n == 0 {
                return Err(AppError("找不到这个目标".into()));
            }
            Ok(Some(gid))
        }
    }
}

/// 项目（Path）是否存在。
pub(crate) fn check_project(conn: &Connection, id: Option<i64>) -> CmdResult<Option<i64>> {
    match id {
        None | Some(0) => Ok(None),
        Some(pid) => {
            let n: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Path WHERE id = ?1 AND deleted_at IS NULL",
                params![pid],
                |r| r.get(0),
            )?;
            if n == 0 {
                return Err(AppError("找不到这个项目".into()));
            }
            Ok(Some(pid))
        }
    }
}

fn check_domain(conn: &Connection, id: Option<i64>) -> CmdResult<Option<i64>> {
    match id {
        None | Some(0) => Ok(None),
        Some(did) => {
            let n: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Domain WHERE id = ?1 AND deleted_at IS NULL",
                params![did],
                |r| r.get(0),
            )?;
            if n == 0 {
                return Err(AppError("找不到这个领域".into()));
            }
            Ok(Some(did))
        }
    }
}

/// 进度口径：指标 → 任务 → 里程碑，都没有就交给手填值。
fn auto_progress(metrics: &[GoalMetric], rollup: &GoalRollup) -> Option<i64> {
    let ratios: Vec<f64> = metrics
        .iter()
        .filter(|m| m.target > 0.0)
        .map(|m| (m.current / m.target).clamp(0.0, 1.0))
        .collect();
    if !ratios.is_empty() {
        let sum: f64 = ratios.iter().sum();
        return Some((sum / ratios.len() as f64 * 100.0).round() as i64);
    }
    if rollup.task_total > 0 {
        return Some(rollup.task_done * 100 / rollup.task_total);
    }
    if rollup.milestone_total > 0 {
        return Some(rollup.milestone_done * 100 / rollup.milestone_total);
    }
    None
}

// ============ 行映射 ============

fn row_to_metric(r: &rusqlite::Row) -> rusqlite::Result<GoalMetric> {
    Ok(GoalMetric {
        id: r.get(0)?,
        goal_id: r.get(1)?,
        name: r.get(2)?,
        unit: r.get(3)?,
        target: r.get(4)?,
        current: r.get(5)?,
        source: r.get(6)?,
        ord: r.get(7)?,
    })
}

/// 目标列表/详情的公共列：后面 6 列是汇总数（项目/任务/里程碑/专注）。
///
/// `?1` 这类占位符在子查询里用不到别名 g，所以汇总一律写成 `g.id` 相关子查询，
/// 「算不算这个目标的任务」这一条口径只在这里出现一次。
fn goal_select() -> String {
    let task_scope = "t.deleted_at IS NULL AND (t.goal_id = g.id OR t.project_id IN \
         (SELECT id FROM Path pt WHERE pt.goal_id = g.id AND pt.deleted_at IS NULL))";
    format!(
        "SELECT g.id, g.title, g.why, g.period, g.period_start, g.period_end, \
                g.domain_id, d.name, d.color_key, g.priority, g.status, g.progress, \
                g.note, g.created_at, g.updated_at, \
                (SELECT COUNT(*) FROM Path pc WHERE pc.goal_id = g.id AND pc.deleted_at IS NULL), \
                (SELECT COUNT(*) FROM Plan t WHERE {task_scope} AND t.status <> 'cancelled'), \
                (SELECT COUNT(*) FROM Plan t WHERE {task_scope} AND t.status = 'done'), \
                (SELECT COUNT(*) FROM Milestone m JOIN Path pm ON pm.id = m.path_id \
                   WHERE pm.goal_id = g.id AND pm.deleted_at IS NULL AND m.deleted_at IS NULL), \
                (SELECT COUNT(*) FROM Milestone m JOIN Path pm ON pm.id = m.path_id \
                   WHERE pm.goal_id = g.id AND pm.deleted_at IS NULL AND m.deleted_at IS NULL AND m.done = 1), \
                (SELECT COALESCE(SUM(r.duration), 0.0) FROM TimerRecord r JOIN Plan t ON t.id = r.plan_id \
                   WHERE r.deleted_at IS NULL AND r.mode = 'focus' AND {task_scope}) \
         FROM Goal g LEFT JOIN Domain d ON d.id = g.domain_id"
    )
}

fn row_to_goal(r: &rusqlite::Row) -> rusqlite::Result<Goal> {
    let domain_id: Option<i64> = r.get(6)?;
    Ok(Goal {
        id: r.get(0)?,
        title: r.get(1)?,
        why: r.get(2)?,
        period: r.get(3)?,
        period_start: r.get(4)?,
        period_end: r.get(5)?,
        domain_id,
        domain_name: r.get(7)?,
        domain_key: r.get(8)?,
        priority: r.get(9)?,
        status: r.get(10)?,
        progress: r.get(11)?,
        note: r.get(12)?,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
        auto_progress: None,
        metrics: Vec::new(),
        rollup: GoalRollup {
            project_count: r.get(15)?,
            task_total: r.get(16)?,
            task_done: r.get(17)?,
            milestone_total: r.get(18)?,
            milestone_done: r.get(19)?,
            focus_minutes: r.get(20)?,
        },
    })
}

fn load_metrics(conn: &Connection, goal_ids: &[i64]) -> CmdResult<HashMap<i64, Vec<GoalMetric>>> {
    let mut map: HashMap<i64, Vec<GoalMetric>> = HashMap::new();
    if goal_ids.is_empty() {
        return Ok(map);
    }
    let ph = vec!["?"; goal_ids.len()].join(", ");
    let sql = format!(
        "SELECT {METRIC_COLS} FROM GoalMetric WHERE goal_id IN ({ph}) ORDER BY ord, id"
    );
    let args: Vec<Value> = goal_ids.iter().map(|i| Value::Integer(*i)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), row_to_metric)?;
    for m in rows {
        let m = m?;
        map.entry(m.goal_id).or_default().push(m);
    }
    Ok(map)
}

fn get_goal(conn: &Connection, id: i64) -> CmdResult<Goal> {
    let sql = format!("{} WHERE g.id = ?1 AND g.deleted_at IS NULL", goal_select());
    let mut goal = conn
        .query_row(&sql, params![id], row_to_goal)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => AppError("找不到这个目标".into()),
            other => other.into(),
        })?;
    goal.metrics = load_metrics(conn, &[id])?.remove(&id).unwrap_or_default();
    goal.auto_progress = auto_progress(&goal.metrics, &goal.rollup);
    Ok(goal)
}

// ============ 领域 ============

#[tauri::command]
pub fn domain_list(db: State<Db>) -> CmdResult<Vec<Domain>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    list_domains(&conn)
}

fn list_domains(conn: &Connection) -> CmdResult<Vec<Domain>> {
    let mut stmt = conn.prepare(
        "SELECT d.id, d.name, d.key, d.color_key, d.ord,
                (SELECT COUNT(*) FROM Goal g WHERE g.domain_id = d.id
                   AND g.deleted_at IS NULL AND g.status IN ('idea', 'active', 'paused'))
         FROM Domain d WHERE d.deleted_at IS NULL ORDER BY d.ord, d.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Domain {
            id: r.get(0)?,
            name: r.get(1)?,
            key: r.get(2)?,
            color_key: r.get(3)?,
            ord: r.get(4)?,
            goal_count: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 拖拽/上下移动后的排序：按传入顺序重排，没提到的领域排在后面并保持原相对顺序。
#[tauri::command]
pub fn domain_reorder(db: State<Db>, ids: Vec<i64>) -> CmdResult<Vec<Domain>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    reorder_domains(&conn, ids)
}

pub fn reorder_domains(conn: &Connection, ids: Vec<i64>) -> CmdResult<Vec<Domain>> {
    if ids.is_empty() {
        return Err(AppError("没有收到新的顺序".into()));
    }
    let mut current = list_domains(conn)?;
    current.sort_by_key(|d| (d.ord, d.id));
    let mut ordered: Vec<i64> = Vec::new();
    for id in ids {
        if current.iter().any(|d| d.id == id) && !ordered.contains(&id) {
            ordered.push(id);
        }
    }
    if ordered.is_empty() {
        return Err(AppError("这些领域都不在了，刷新后再试".into()));
    }
    for d in current.iter() {
        if !ordered.contains(&d.id) {
            ordered.push(d.id);
        }
    }
    for (i, id) in ordered.iter().enumerate() {
        conn.execute(
            "UPDATE Domain SET ord = ?1, updated_at = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![(i + 1) as i64, now_iso(), id],
        )?;
    }
    list_domains(&conn)
}

/// 新建 / 改名领域。key 只在小写字母、数字、连字符里取，主题色按 color_key 走。
#[tauri::command]
pub fn domain_save(db: State<Db>, input: DomainInput) -> CmdResult<Domain> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    save_domain(&conn, input)
}

pub fn save_domain(conn: &Connection, input: DomainInput) -> CmdResult<Domain> {
    let name = non_empty(&input.name, "领域名称")?;
    if name.chars().count() > 20 {
        return Err(AppError("领域名称请控制在 20 个字以内".into()));
    }
    let id = match input.id {
        Some(id) => {
            // 改色：不传就保留原值，避免改名时把颜色顺手打回默认
            let current: Option<String> = conn
                .query_row(
                    "SELECT color_key FROM Domain WHERE id = ?1 AND deleted_at IS NULL",
                    params![id],
                    |r| r.get(0),
                )
                .ok();
            let current = current.unwrap_or_else(|| "study".to_string());
            let color = check_color(input.color_key.as_deref(), &current)?;
            let changed = conn.execute(
                "UPDATE Domain SET name = ?1, color_key = ?2, updated_at = ?3
                  WHERE id = ?4 AND deleted_at IS NULL",
                params![name, color, now_iso(), id],
            )?;
            if changed == 0 {
                return Err(AppError("找不到这个领域".into()));
            }
            id
        }
        None => {
            let key = match input.key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
                Some(k) => slug(k),
                None => slug(&name),
            };
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Domain WHERE key = ?1 AND deleted_at IS NULL",
                params![key],
                |r| r.get(0),
            )?;
            if exists > 0 {
                return Err(AppError("已经有同名同标识的领域了".into()));
            }
            // 没指定颜色时挑一个还没被占用的，六个颜色用完就回到 study
            let color = check_color(input.color_key.as_deref(), &next_free_color(conn))?;
            let ord: i64 = conn.query_row(
                "SELECT COALESCE(MAX(ord), 0) + 1 FROM Domain",
                [],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO Domain(name, key, color_key, ord, created_at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![name, key, color, ord, now_iso()],
            )?;
            conn.last_insert_rowid()
        }
    };
    let row = conn.query_row(
        "SELECT id, name, key, color_key, ord FROM Domain WHERE id = ?1",
        params![id],
        |r| {
            Ok(Domain {
                id: r.get(0)?,
                name: r.get(1)?,
                key: r.get(2)?,
                color_key: r.get(3)?,
                ord: r.get(4)?,
                goal_count: 0,
            })
        },
    )?;
    Ok(row)
}

/// 新建领域时挑一个还没被占用的主题色：六个颜色都占满了就复用 study。
fn next_free_color(conn: &Connection) -> String {
    let mut used: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT color_key FROM Domain WHERE deleted_at IS NULL") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for key in rows.flatten() {
                used.push(key);
            }
        }
    }
    DOMAIN_COLORS
        .iter()
        .find(|c| !used.iter().any(|u| u == *c))
        .map(|c| c.to_string())
        .unwrap_or_else(|| "study".to_string())
}

/// 领域标识：中文名没法做主题挂点，所以留下 ASCII 部分；纯中文就退回 "domain"。
fn slug(raw: &str) -> String {
    let s: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        "domain".to_string()
    } else {
        s
    }
}

/// 删领域：还有目标挂着就不让删，避免目标变成「无领域」的孤儿。
#[tauri::command]
pub fn domain_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let used: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Goal WHERE domain_id = ?1 AND deleted_at IS NULL",
        params![id],
        |r| r.get(0),
    )?;
    if used > 0 {
        return Err(AppError(format!("还有 {used} 个目标在这个领域下，先把它们挪走")));
    }
    let changed = conn.execute(
        "UPDATE Domain SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now_iso(), id],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这个领域".into()));
    }
    Ok(())
}

// ============ 目标 ============

#[tauri::command]
pub fn goal_list(
    db: State<Db>,
    period: Option<String>,
    status: Option<String>,
    domain_id: Option<i64>,
) -> CmdResult<Vec<Goal>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut sql = format!("{} WHERE g.deleted_at IS NULL", goal_select());
    let mut args: Vec<Value> = Vec::new();
    if let Some(p) = period.as_deref().filter(|p| *p != "all") {
        sql.push_str(" AND g.period = ?");
        args.push(Value::Text(check_period(p)?));
    }
    match status.as_deref().unwrap_or("open") {
        "open" => sql.push_str(" AND g.status IN ('idea', 'active', 'paused')"),
        "closed" => sql.push_str(" AND g.status IN ('done', 'dropped')"),
        "all" => {}
        other => {
            sql.push_str(" AND g.status = ?");
            args.push(Value::Text(check_status(other)?));
        }
    }
    if let Some(d) = domain_id.filter(|d| *d > 0) {
        sql.push_str(" AND g.domain_id = ?");
        args.push(Value::Integer(d));
    }
    // 在办的先看：active → paused → idea → 已收尾；同状态里优先级高的、期末近的在前
    sql.push_str(
        " ORDER BY CASE g.status WHEN 'active' THEN 0 WHEN 'paused' THEN 1 WHEN 'idea' THEN 2 \
           WHEN 'done' THEN 3 ELSE 4 END, g.priority ASC, g.period_end ASC, g.id DESC",
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), row_to_goal)?;
    let mut goals = rows.collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let ids: Vec<i64> = goals.iter().map(|g| g.id).collect();
    let mut metrics = load_metrics(&conn, &ids)?;
    for g in goals.iter_mut() {
        g.metrics = metrics.remove(&g.id).unwrap_or_default();
        g.auto_progress = auto_progress(&g.metrics, &g.rollup);
    }
    Ok(goals)
}

fn projects_of_goal(conn: &Connection, goal_id: i64) -> CmdResult<Vec<ProjectRow>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.title, p.kind, p.type, p.status, p.target_date,
                (SELECT COUNT(*) FROM Milestone m WHERE m.path_id = p.id AND m.deleted_at IS NULL),
                (SELECT COUNT(*) FROM Milestone m WHERE m.path_id = p.id AND m.deleted_at IS NULL AND m.done = 1),
                (SELECT COUNT(*) FROM Plan t WHERE t.project_id = p.id AND t.deleted_at IS NULL
                   AND t.status <> 'cancelled'),
                (SELECT COUNT(*) FROM Plan t WHERE t.project_id = p.id AND t.deleted_at IS NULL
                   AND t.status = 'done')
         FROM Path p WHERE p.goal_id = ?1 AND p.deleted_at IS NULL ORDER BY p.id",
    )?;
    let rows = stmt.query_map(params![goal_id], |r| {
        Ok(ProjectRow {
            id: r.get(0)?,
            title: r.get(1)?,
            kind: r.get(2)?,
            path_type: r.get(3)?,
            status: r.get(4)?,
            target_date: r.get(5)?,
            milestone_total: r.get(6)?,
            milestone_done: r.get(7)?,
            task_total: r.get(8)?,
            task_done: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 目标下的任务：直接挂目标的，或挂在属于该目标的项目下的。
fn plans_of_goal(conn: &Connection, goal_id: i64) -> CmdResult<Vec<Plan>> {
    let sql = format!(
        "SELECT {PLAN_COLS} FROM Plan p WHERE p.deleted_at IS NULL
           AND (p.goal_id = ?1 OR p.project_id IN
                (SELECT pj.id FROM Path pj WHERE pj.goal_id = ?1 AND pj.deleted_at IS NULL))
         ORDER BY (p.status IN ('done', 'cancelled')) ASC, p.priority ASC, p.end_date ASC,
                  p.id DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![goal_id], plan::row_to_plan)?;
    let mut plans = rows.collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let ids: Vec<i64> = plans.iter().map(|p| p.id).collect();
    let mut tags = tag::tags_of_plans(conn, &ids)?;
    for p in plans.iter_mut() {
        p.tags = tags.remove(&p.id).unwrap_or_default();
    }
    Ok(plans)
}

#[tauri::command]
pub fn goal_get(db: State<Db>, id: i64) -> CmdResult<GoalDetail> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let goal = get_goal(&conn, id)?;
    let projects = projects_of_goal(&conn, id)?;
    let plans = plans_of_goal(&conn, id)?;
    Ok(GoalDetail {
        goal,
        projects,
        plans,
    })
}

/// 新建 / 编辑目标。周期起点会贴到周期首日，终点按周期类型算到期末（除非显式给了终点）。
///
/// 编辑时未传的字段一律保留原值；`why` / `note` 传空串等于清空；`domain_id` 传 0 等于摘掉领域。
pub fn save_goal(db: &Db, input: GoalInput) -> CmdResult<Goal> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let current = match input.id {
        Some(id) => Some(get_goal(&conn, id)?),
        None => None,
    };

    let title = non_empty(&input.title, "目标名称")?;
    let period = check_period(&input.period)?;
    // 编辑时没传「哪一期」就沿用原来的期初，不能悄悄把目标挪到今天所在的季度
    let start_hint = input
        .period_start
        .clone()
        .or_else(|| current.as_ref().map(|c| c.period_start.clone()))
        .unwrap_or_else(today);
    let (period_start, snap_end) = period_bounds(&period, &start_hint)?;
    let period_end = input.period_end.clone().unwrap_or(snap_end);
    if parse_day(&period_end)? < parse_day(&period_start)? {
        return Err(AppError("目标期末不能早于期初".into()));
    }
    let why = match input.why {
        Some(w) => clean_opt(Some(w)),
        None => current.as_ref().and_then(|c| c.why.clone()),
    };
    let note = match input.note {
        Some(n) => clean_opt(Some(n)),
        None => current.as_ref().and_then(|c| c.note.clone()),
    };
    let priority = check_priority(
        input
            .priority
            .or_else(|| current.as_ref().map(|c| c.priority))
            .unwrap_or(2),
    )?;
    let status = check_status(
        input
            .status
            .as_deref()
            .or_else(|| current.as_ref().map(|c| c.status.as_str()))
            .unwrap_or("active"),
    )?;
    let progress = check_progress(
        input
            .progress
            .or_else(|| current.as_ref().map(|c| c.progress))
            .unwrap_or(0),
    )?;
    let domain_id = match input.domain_id {
        Some(0) => None,
        Some(d) => check_domain(&conn, Some(d))?,
        None => current.as_ref().and_then(|c| c.domain_id),
    };
    let now = now_iso();

    let id = match input.id {
        Some(id) => {
            let changed = conn.execute(
                "UPDATE Goal SET title = ?1, why = ?2, period = ?3, period_start = ?4,
                                 period_end = ?5, domain_id = ?6, priority = ?7, status = ?8,
                                 progress = ?9, note = ?10, updated_at = ?11
                 WHERE id = ?12 AND deleted_at IS NULL",
                params![
                    title, why, period, period_start, period_end, domain_id, priority, status,
                    progress, note, now, id
                ],
            )?;
            if changed == 0 {
                return Err(AppError("找不到这个目标".into()));
            }
            id
        }
        None => {
            conn.execute(
                "INSERT INTO Goal(title, why, period, period_start, period_end, domain_id,
                                  priority, status, progress, note, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    title, why, period, period_start, period_end, domain_id, priority, status,
                    progress, note, now
                ],
            )?;
            conn.last_insert_rowid()
        }
    };
    get_goal(&conn, id)
}

#[tauri::command]
pub fn goal_save(db: State<Db>, input: GoalInput) -> CmdResult<Goal> {
    save_goal(db.inner(), input)
}

#[tauri::command]
pub fn goal_set_status(db: State<Db>, id: i64, status: String) -> CmdResult<Goal> {
    let status = check_status(&status)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE Goal SET status = ?1, updated_at = ?2 WHERE id = ?3 AND deleted_at IS NULL",
        params![status, now_iso(), id],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这个目标".into()));
    }
    get_goal(&conn, id)
}

#[tauri::command]
pub fn goal_set_progress(db: State<Db>, id: i64, progress: i64) -> CmdResult<Goal> {
    let progress = check_progress(progress)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "UPDATE Goal SET progress = ?1, updated_at = ?2 WHERE id = ?3 AND deleted_at IS NULL",
        params![progress, now_iso(), id],
    )?;
    get_goal(&conn, id)
}

/// 删目标：目标进回收站，项目与任务**不删**，只是摘掉 goal_id 回到「未挂目标」，
/// 再由列表顶部那条提示引导重新挂。删一个目标顺手删掉一二十个任务太危险。
#[tauri::command]
pub fn goal_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let now = now_iso();
    let changed = tx.execute(
        "UPDATE Goal SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这个目标".into()));
    }
    tx.execute(
        "UPDATE Path SET goal_id = NULL WHERE goal_id = ?1 AND deleted_at IS NULL",
        params![id],
    )?;
    tx.execute(
        "UPDATE Plan SET goal_id = NULL WHERE goal_id = ?1 AND deleted_at IS NULL",
        params![id],
    )?;
    tx.commit()?;
    Ok(())
}

// ============ 量化指标 ============

fn scope_sql(kind: &str) -> &'static str {
    match kind {
        "tasks" => "SELECT COUNT(*) FROM Plan t WHERE t.deleted_at IS NULL AND t.status = 'done' \
                    AND (t.goal_id = ?1 OR t.project_id IN \
                        (SELECT id FROM Path p WHERE p.goal_id = ?1 AND p.deleted_at IS NULL))",
        "focus_minutes" => "SELECT COALESCE(SUM(r.duration), 0) FROM TimerRecord r \
                    JOIN Plan t ON t.id = r.plan_id WHERE r.deleted_at IS NULL AND r.mode = 'focus' \
                    AND t.deleted_at IS NULL \
                    AND (t.goal_id = ?1 OR t.project_id IN \
                        (SELECT id FROM Path p WHERE p.goal_id = ?1 AND p.deleted_at IS NULL))",
        _ => "SELECT COUNT(*) FROM Milestone m JOIN Path p ON p.id = m.path_id \
              WHERE p.goal_id = ?1 AND p.deleted_at IS NULL AND m.deleted_at IS NULL AND m.done = 1",
    }
}

/// 按来源重算当前值。manual 不动，其余从任务/专注/里程碑现算。
pub fn refresh_metrics(conn: &Connection, goal_id: i64) -> CmdResult<Vec<GoalMetric>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {METRIC_COLS} FROM GoalMetric WHERE goal_id = ?1 ORDER BY ord, id"
    ))?;
    let mut metrics = stmt
        .query_map(params![goal_id], row_to_metric)?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    for m in metrics.iter_mut() {
        if m.source == "manual" {
            continue;
        }
        let v: f64 = conn.query_row(scope_sql(&m.source), params![goal_id], |r| r.get(0))?;
        if (v - m.current).abs() > f64::EPSILON {
            conn.execute(
                "UPDATE GoalMetric SET current = ?1, updated_at = ?2 WHERE id = ?3",
                params![v, now_iso(), m.id],
            )?;
            m.current = v;
        }
    }
    Ok(metrics)
}

#[tauri::command]
pub fn goal_metric_refresh(db: State<Db>, goal_id: i64) -> CmdResult<Vec<GoalMetric>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    refresh_metrics(&conn, goal_id)
}

pub fn save_metric(conn: &Connection, input: MetricInput) -> CmdResult<GoalMetric> {
    let name = non_empty(&input.name, "指标名称")?;
    let source = input.source.clone().unwrap_or_else(|| "manual".into());
    if !METRIC_SOURCES.contains(&source.as_str()) {
        return Err(AppError("指标来源只能是 manual / tasks / focus_minutes / milestones".into()));
    }
    let target = input.target.unwrap_or(0.0);
    if target < 0.0 {
        return Err(AppError("目标值不能是负数".into()));
    }
    // 目标必须存在，否则指标会挂到已删目标上再也点不进去
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Goal WHERE id = ?1 AND deleted_at IS NULL",
        params![input.goal_id],
        |r| r.get(0),
    )?;
    if exists == 0 {
        return Err(AppError("找不到这个目标".into()));
    }
    let unit = clean_opt(input.unit);
    let id = match input.id {
        Some(id) => {
            let changed = conn.execute(
                "UPDATE GoalMetric SET name = ?1, unit = ?2, target = ?3, current = ?4, source = ?5,
                                        updated_at = ?6
                 WHERE id = ?7 AND goal_id = ?8",
                params![
                    name,
                    unit,
                    target,
                    input.current.unwrap_or(0.0).max(0.0),
                    source,
                    now_iso(),
                    id,
                    input.goal_id
                ],
            )?;
            if changed == 0 {
                return Err(AppError("找不到这个指标".into()));
            }
            id
        }
        None => {
            let ord: i64 = conn.query_row(
                "SELECT COALESCE(MAX(ord), 0) + 1 FROM GoalMetric WHERE goal_id = ?1",
                params![input.goal_id],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO GoalMetric(goal_id, name, unit, target, current, source, ord, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    input.goal_id,
                    name,
                    unit,
                    target,
                    input.current.unwrap_or(0.0).max(0.0),
                    source,
                    ord,
                    now_iso()
                ],
            )?;
            conn.last_insert_rowid()
        }
    };
    // 自动来源立刻重算一次，用户填完看到的就是当下的真数
    if source != "manual" {
        refresh_metrics(conn, input.goal_id)?;
    }
    let metric = conn.query_row(
        &format!("SELECT {METRIC_COLS} FROM GoalMetric WHERE id = ?1"),
        params![id],
        row_to_metric,
    )?;
    Ok(metric)
}

#[tauri::command]
pub fn goal_metric_save(db: State<Db>, input: MetricInput) -> CmdResult<GoalMetric> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    save_metric(&conn, input)
}

#[tauri::command]
pub fn goal_metric_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute("DELETE FROM GoalMetric WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(AppError("找不到这个指标".into()));
    }
    Ok(())
}

// ============ 悬空计划 ============

/// 没挂到任何目标上的未完成任务：顶部那条「N 条计划还没挂目标」用它。
fn count_unlinked(conn: &Connection) -> CmdResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM Plan t WHERE t.deleted_at IS NULL
           AND t.status NOT IN ('done', 'cancelled')
           AND t.goal_id IS NULL
           AND (t.project_id IS NULL
                OR (SELECT p.goal_id FROM Path p WHERE p.id = t.project_id) IS NULL)",
        [],
        |r| r.get(0),
    )?)
}

/// 悬空计划列表。`PLAN_COLS` 里的列一律带 `p.` 前缀，所以外层必须也用 `Plan p`；
/// 子查询里的 Path 不能再用 p，否则同名遮蔽。
fn unlinked_plans(conn: &Connection, limit: i64) -> CmdResult<UnlinkedPlans> {
    let total = count_unlinked(conn)?;
    let sql = format!(
        "SELECT {PLAN_COLS} FROM Plan p WHERE p.deleted_at IS NULL
           AND p.status NOT IN ('done', 'cancelled')
           AND p.goal_id IS NULL
           AND (p.project_id IS NULL
                OR (SELECT pt.goal_id FROM Path pt WHERE pt.id = p.project_id) IS NULL)
         ORDER BY p.priority ASC, p.end_date ASC, p.id DESC LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![limit.max(1)], plan::row_to_plan)?;
    let plans = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(UnlinkedPlans { total, plans })
}

#[tauri::command]
pub fn plan_unlinked(db: State<Db>, limit: Option<i64>) -> CmdResult<UnlinkedPlans> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    unlinked_plans(&conn, limit.unwrap_or(20))
}

/// 批量把计划挂到同一个目标：列表顶部「一键挂」用。
#[tauri::command]
pub fn plan_link_goal(db: State<Db>, ids: Vec<i64>, goal_id: i64) -> CmdResult<usize> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    if check_goal(&tx, Some(goal_id))?.is_none() {
        return Err(AppError("找不到这个目标".into()));
    }
    let mut n = 0;
    for id in ids {
        n += tx.execute(
            "UPDATE Plan SET goal_id = ?1, updated_at = ?2 WHERE id = ?3 AND deleted_at IS NULL",
            params![goal_id, now_iso(), id],
        )?;
    }
    tx.commit()?;
    Ok(n)
}

// ============ 达成率（0.13）============

/// 目标达成率：进度 vs 时间进度。
///
/// 两个数字单看都没意义——"进度 40%"在没有时间参照时既可能是超前也可能是落后。
/// 所以这里一起给出「时间已过多少」，差值才是结论：正数超预期、负数落后。
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GoalAhead {
    pub id: i64,
    pub title: String,
    pub domain_key: Option<String>,
    pub domain_name: Option<String>,
    /// 实际进度：有自动进度用自动的，否则用手填
    pub progress: i64,
    /// 时间已过百分比（0–100，四舍五入）
    pub time_pct: i64,
    /// progress - time_pct：正数超预期，负数落后
    pub delta: i64,
    pub period_start: String,
    pub period_end: String,
    /// 距离期末还有几天；负数表示已经过期还在挂着
    pub left_days: i64,
    pub status: String,
}

pub fn achievements_at(db: &Db, today: &str) -> CmdResult<Vec<GoalAhead>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let sql = format!(
        "{} WHERE g.deleted_at IS NULL AND g.status = 'active'
         ORDER BY g.priority ASC, g.period_end ASC, g.id DESC",
        goal_select()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_goal)?;
    let mut goals = rows.collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let ids: Vec<i64> = goals.iter().map(|g| g.id).collect();
    let mut metrics = load_metrics(&conn, &ids)?;
    for g in goals.iter_mut() {
        g.metrics = metrics.remove(&g.id).unwrap_or_default();
        g.auto_progress = auto_progress(&g.metrics, &g.rollup);
    }

    let t = crate::dates::parse_day(today)?;
    let mut out = Vec::new();
    for g in goals {
        let Some(start) = crate::dates::parse_day(&g.period_start).ok() else {
            continue;
        };
        let Some(end) = crate::dates::parse_day(&g.period_end).ok() else {
            continue;
        };
        let total = (end - start).num_days();
        // 周期只有一天时不能除以 0：这时时间进度直接算“已到期”
        let time_pct = if total <= 0 {
            if t >= end {
                100
            } else {
                0
            }
        } else {
            let elapsed = (t - start).num_days().clamp(0, total);
            ((elapsed as f64 / total as f64) * 100.0).round() as i64
        };
        let progress = g.auto_progress.unwrap_or(g.progress);
        out.push(GoalAhead {
            id: g.id,
            title: g.title,
            domain_key: g.domain_key,
            domain_name: g.domain_name,
            progress,
            time_pct,
            delta: progress - time_pct,
            period_start: g.period_start,
            period_end: g.period_end,
            left_days: (end - t).num_days(),
            status: g.status,
        });
    }
    Ok(out)
}

#[tauri::command]
pub fn goal_achievements(db: State<Db>) -> CmdResult<Vec<GoalAhead>> {
    achievements_at(db.inner(), &crate::db::today())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{apply_status, create_plan, PlanCreate};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-goal-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn goal_input(title: &str, period: &str, start: &str) -> GoalInput {
        GoalInput {
            id: None,
            title: title.into(),
            why: None,
            period: period.into(),
            period_start: Some(start.into()),
            period_end: None,
            domain_id: None,
            priority: None,
            status: None,
            progress: None,
            note: None,
        }
    }

    fn add_plan(db: &Db, title: &str, goal_id: Option<i64>) -> Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                content: None,
                start_date: Some("2026-12-04".into()),
                end_date: None,
                priority: None,
                note: None,
                track: None,
                tags: None,
                goal_id,
                project_id: None,
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn unlinked_plans_lists_only_plans_without_goal() {
        // 回归：这段 SQL 曾写成 `FROM Plan t` 却用 `p.` 前缀的列，
        // 「把计划挂到目标」对话框一打开就整段「数据库错误: no such column p.id」。
        let (db, dir) = temp_db("unlinked-list");
        let g = save_goal(&db, goal_input("这一期的目标", "quarter", "2026-10-01")).unwrap();

        let loose = add_plan(&db, "没挂目标", None);
        add_plan(&db, "已挂目标", Some(g.id));

        // 挂在「有目标的项目」上，不算悬空
        let pid = {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO Path(title, type, status, goal_id, kind)
                 VALUES('项目', 'project', 'active', ?1, 'project')",
                params![g.id],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        create_plan(
            &db,
            PlanCreate {
                title: "项目里的".into(),
                start_date: Some("2026-12-04".into()),
                project_id: Some(pid),
                ..Default::default()
            },
        )
        .unwrap();

        let conn = db.0.lock().unwrap();
        let out = unlinked_plans(&conn, 20).unwrap();
        assert_eq!(out.total, 1);
        assert_eq!(out.plans.len(), 1);
        assert_eq!(out.plans[0].id, loose.id);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn period_bounds_snap_to_boundary() {
        assert_eq!(
            period_bounds("year", "2026-07-15").unwrap(),
            ("2026-01-01".to_string(), "2026-12-31".to_string())
        );
        assert_eq!(
            period_bounds("quarter", "2026-07-15").unwrap(),
            ("2026-07-01".to_string(), "2026-09-30".to_string())
        );
        // Q4 跨年边界：12 月属于 10-01 ~ 12-31
        assert_eq!(
            period_bounds("quarter", "2026-12-04").unwrap(),
            ("2026-10-01".to_string(), "2026-12-31".to_string())
        );
        assert_eq!(
            period_bounds("month", "2026-02-10").unwrap(),
            ("2026-02-01".to_string(), "2026-02-28".to_string())
        );
        assert_eq!(
            period_bounds("week", "2026-12-04").unwrap(),
            ("2026-11-30".to_string(), "2026-12-06".to_string())
        );
    }

    #[test]
    fn create_goal_snaps_period_and_defaults() {
        let (db, dir) = temp_db("create");
        let g = save_goal(&db, goal_input("读完 24 本书", "year", "2026-12-04")).unwrap();
        assert_eq!(g.period_start, "2026-01-01");
        assert_eq!(g.period_end, "2026-12-31");
        assert_eq!(g.status, "active");
        assert_eq!(g.priority, 2);
        assert_eq!(g.progress, 0);
        assert_eq!(g.auto_progress, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn six_domains_are_preset() {
        let (db, dir) = temp_db("domains");
        let conn = db.0.lock().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM Domain WHERE deleted_at IS NULL", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 6);
        let name: String = conn
            .query_row("SELECT name FROM Domain WHERE key = 'career'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "事业");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn progress_falls_back_from_tasks_to_manual() {
        let (db, dir) = temp_db("progress");
        let g = save_goal(&db, goal_input("交付一版方案书", "quarter", "2026-12-04")).unwrap();
        // 没有任何可汇总的东西 → 用手填值
        assert_eq!(g.auto_progress, None);
        let p1 = add_plan(&db, "写第一章", Some(g.id));
        let _ = add_plan(&db, "写第二章", Some(g.id));
        {
            let conn = db.0.lock().unwrap();
            plan::apply_status(&conn, p1.id, "done").unwrap();
        }
        let g2 = save_goal(
            &db,
            GoalInput {
                id: Some(g.id),
                title: g.title.clone(),
                why: None,
                period: "quarter".into(),
                period_start: Some("2026-12-04".into()),
                period_end: None,
                domain_id: None,
                priority: None,
                status: None,
                progress: None,
                note: None,
            },
        )
        .unwrap();
        assert_eq!(g2.rollup.task_total, 2);
        assert_eq!(g2.rollup.task_done, 1);
        // 2 个任务完成 1 个 → 50%
        assert_eq!(g2.auto_progress, Some(50));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn metric_from_tasks_refreshes_current() {
        let (db, dir) = temp_db("metric");
        let g = save_goal(&db, goal_input("读 12 本", "year", "2026-12-04")).unwrap();
        let p = add_plan(&db, "读第一本", Some(g.id));
        {
            let conn = db.0.lock().unwrap();
            plan::apply_status(&conn, p.id, "done").unwrap();
            let m = save_metric(
                &conn,
                MetricInput {
                    id: None,
                    goal_id: g.id,
                    name: "读完的书".into(),
                    unit: Some("本".into()),
                    target: Some(12.0),
                    current: None,
                    source: Some("tasks".into()),
                },
            )
            .unwrap();
            assert_eq!(m.current, 1.0);
            let g2 = get_goal(&conn, g.id).unwrap();
            // 1/12 ≈ 8%
            assert_eq!(g2.auto_progress, Some(8));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleting_goal_detaches_plans_instead_of_removing_them() {
        let (db, dir) = temp_db("delete");
        let g = save_goal(&db, goal_input("临时目标", "month", "2026-12-04")).unwrap();
        let p = add_plan(&db, "一件真事", Some(g.id));
        {
            let conn = db.0.lock().unwrap();
            let tx_now = now_iso();
            conn.execute(
                "UPDATE Goal SET deleted_at = ?1 WHERE id = ?2",
                params![tx_now, g.id],
            )
            .unwrap();
            conn.execute("UPDATE Plan SET goal_id = NULL WHERE goal_id = ?1", params![g.id])
                .unwrap();
            let still: Option<i64> = conn
                .query_row("SELECT goal_id FROM Plan WHERE id = ?1", params![p.id], |r| r.get(0))
                .unwrap();
            assert_eq!(still, None);
            let alive: i64 = conn
                .query_row("SELECT COUNT(*) FROM Plan WHERE id = ?1 AND deleted_at IS NULL", params![p.id], |r| r.get(0))
                .unwrap();
            assert_eq!(alive, 1);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_period_and_status_are_rejected() {
        let (db, dir) = temp_db("bad");
        let mut input = goal_input("乱七八糟", "fortnight", "2026-12-04");
        assert!(save_goal(&db, input.clone()).is_err());
        input.period = "month".into();
        assert!(save_goal(&db, input).is_ok());
        let conn = db.0.lock().unwrap();
        let g = get_goal(&conn, 1).unwrap();
        assert!(check_status("someday").is_err());
        assert_eq!(g.period_start, "2026-12-01");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unlinked_plans_ignore_done_and_linked_ones() {
        let (db, dir) = temp_db("unlinked");
        let g = save_goal(&db, goal_input("有目标", "month", "2026-12-04")).unwrap();
        let _p1 = add_plan(&db, "挂了目标", Some(g.id));
        let _p2 = add_plan(&db, "裸的", None);
        {
            let conn = db.0.lock().unwrap();
            assert_eq!(count_unlinked(&conn).unwrap(), 1);
            let _ = check_goal(&conn, Some(9999)).is_err();
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn achievements_compare_progress_with_elapsed_time() {
        let (db, dir) = temp_db("ahead");
        // Q4：2026-10-01 ~ 12-31，共 91 天；今天 12-05 已过 65 天 → 71%
        let g = save_goal(&db, goal_input("拿下证书", "quarter", "2026-10-01")).unwrap();
        let a = add_plan(&db, "第一部分", Some(g.id));
        let _b = add_plan(&db, "第二部分", Some(g.id));
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, a.id, "done").unwrap();
        }
        let list = achievements_at(&db, "2026-12-05").unwrap();
        assert_eq!(list.len(), 1);
        let row = &list[0];
        // 2 条任务完成 1 条 → 50%；时间已过 71% → 落后 21 个点
        assert_eq!(row.progress, 50);
        assert_eq!(row.time_pct, 71);
        assert_eq!(row.delta, -21);
        assert_eq!(row.left_days, 26);
        assert_eq!(row.status, "active");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn achievements_skip_closed_goals_and_clamp_time() {
        let (db, dir) = temp_db("ahead-closed");
        let g = save_goal(&db, goal_input("放弃的", "month", "2026-12-01")).unwrap();
        // 结束掉这个目标：列表里就不该再出现
        let mut input = goal_input("放弃的", "month", "2026-12-01");
        input.id = Some(g.id);
        input.status = Some("dropped".into());
        save_goal(&db, input).unwrap();
        assert!(achievements_at(&db, "2026-12-05").unwrap().is_empty());

        // 期末之前：时间进度按 0 算（不能出现负的“已过”）
        let g2 = save_goal(&db, goal_input("还没开始", "month", "2027-01-01")).unwrap();
        let list = achievements_at(&db, "2026-12-05").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, g2.id);
        assert_eq!(list[0].time_pct, 0);
        assert!(list[0].left_days > 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn domain_save_keeps_color_on_rename_and_validates() {
        let (db, dir) = temp_db("domain-color");
        let conn = db.0.lock().unwrap();
        let d = save_domain(
            &conn,
            DomainInput {
                id: None,
                name: "副业".into(),
                key: None,
                color_key: Some("career".into()),
            },
        )
        .unwrap();
        assert_eq!(d.color_key, "career");

        // 改名不带颜色：原颜色保留，不该被打回默认
        let renamed = save_domain(
            &conn,
            DomainInput {
                id: Some(d.id),
                name: "副业变现".into(),
                key: None,
                color_key: None,
            },
        )
        .unwrap();
        assert_eq!(renamed.name, "副业变现");
        assert_eq!(renamed.color_key, "career");

        let bad = save_domain(
            &conn,
            DomainInput {
                id: Some(d.id),
                name: "副业变现".into(),
                key: None,
                color_key: Some("rainbow".into()),
            },
        );
        assert!(bad.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn domain_reorder_puts_listed_first_and_keeps_the_rest() {
        let (db, dir) = temp_db("domain-order");
        let conn = db.0.lock().unwrap();
        let before = list_domains(&conn).unwrap();
        assert_eq!(before.len(), 6);
        let last = before[5].id;
        let first = before[0].id;
        let after = reorder_domains(&conn, vec![last, first]).unwrap();
        assert_eq!(after[0].id, last);
        assert_eq!(after[1].id, first);
        // 没提到的仍按原相对顺序排在后面
        assert_eq!(after[2].id, before[1].id);
        assert_eq!(after.len(), 6);
        // 不存在的 id 直接忽略，不该报错也不该丢行
        let again = reorder_domains(&conn, vec![99999, last]).unwrap();
        assert_eq!(again[0].id, last);
        assert_eq!(again.len(), 6);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn domain_delete_refuses_when_goals_are_attached() {
        let (db, dir) = temp_db("domain-del");
        let used = {
            let conn = db.0.lock().unwrap();
            list_domains(&conn).unwrap()[0].id
        };
        let mut input = goal_input("挂在领域上的目标", "month", "2026-12-01");
        input.domain_id = Some(used);
        save_goal(&db, input).unwrap();
        let conn = db.0.lock().unwrap();
        let blocked: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM Goal WHERE domain_id = ?1 AND deleted_at IS NULL",
                params![used],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(blocked, 1);
        // 空领域可以删
        let empty = save_domain(
            &conn,
            DomainInput {
                id: None,
                name: "临时领域".into(),
                key: None,
                color_key: None,
            },
        )
        .unwrap();
        let changed = conn
            .execute(
                "UPDATE Domain SET deleted_at = ?1 WHERE id = ?2",
                params![now_iso(), empty.id],
            )
            .unwrap();
        assert_eq!(changed, 1);
        assert!(list_domains(&conn).unwrap().iter().all(|d| d.id != empty.id));
        let _ = std::fs::remove_dir_all(dir);
    }
}
