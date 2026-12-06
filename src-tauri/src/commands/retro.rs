//! 复盘（0.13）：把「这周过得怎么样」变成能看的数据 + 能改的下一步。
//!
//! 与周报分工：周报是对外汇报（六段、给导师看），复盘是对内反思。
//! 这里只做三件事：
//! 1. 按周期算统计（完成率 / 逾期 / 延期 / 专注 / 领域分布）——`stats_at` 是纯函数，只读不写；
//! 2. 存一份复盘（三段文本 + 心情 + 当时的数据快照）；
//! 3. 把「本期没做完的」变成下期的计划草稿，勾选后才落库。
//!
//! 口径与今日看板一致：只算叶子任务（有子任务的父任务不重复计数），
//! 取消不算分母、也不算逾期。

use crate::commands::plan::{create_plan, PlanCreate};
use crate::db::{now_iso, today, AppError, CmdResult, Db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::State;

const KINDS: [&str; 3] = ["day", "week", "month"];
const WEEKDAY_CN: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
/// 草稿最多列这么多条：再多就不是“调整”，是重做一份计划
const MAX_DRAFTS: usize = 12;

fn check_kind(kind: &str) -> CmdResult<String> {
    if KINDS.contains(&kind) {
        Ok(kind.to_string())
    } else {
        Err(AppError("复盘周期只能是日 / 周 / 月".into()))
    }
}

/// 周期首末。周按周一起算，月按自然月，与周报、目标周期保持一致。
pub fn period_of(kind: &str, anchor: &str) -> CmdResult<(NaiveDate, NaiveDate)> {
    let d = crate::dates::parse_day(anchor)?;
    match check_kind(kind)?.as_str() {
        "day" => Ok((d, d)),
        "week" => {
            let m = crate::dates::monday_of(anchor)?;
            Ok((m, crate::dates::week_end(m)))
        }
        _ => {
            let first = NaiveDate::from_ymd_opt(d.year(), d.month(), 1)
                .ok_or_else(|| AppError("这个月的第一天算不出来".into()))?;
            let next = if d.month() == 12 {
                NaiveDate::from_ymd_opt(d.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1)
            }
            .ok_or_else(|| AppError("下个月的第一天算不出来".into()))?;
            Ok((first, next - Duration::days(1)))
        }
    }
}

fn fmt(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// 周期的展示与步进信息。前端不需要自己算月：上一期/下一期的锚点由后端给。
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Period {
    pub kind: String,
    pub start: String,
    pub end: String,
    /// 标题：`12 月 5 日 周六` / `12 月 1 日 – 12 月 7 日` / `2026 年 12 月`
    pub label: String,
    /// 上一期里任意一天、下一期里任意一天：再调一次就是相邻周期
    pub prev_anchor: String,
    pub next_anchor: String,
    /// 是不是包含今天
    pub is_current: bool,
}

pub fn period_at(kind: &str, anchor: &str, today: &str) -> CmdResult<Period> {
    let kind = check_kind(kind)?;
    let (start, end) = period_of(&kind, anchor)?;
    let label = match kind.as_str() {
        "day" => format!(
            "{} 月 {} 日 {}",
            start.month(),
            start.day(),
            WEEKDAY_CN[start.weekday().num_days_from_monday() as usize]
        ),
        "week" => {
            if start.month() == end.month() {
                format!("{} 月 {} 日 – {} 日", start.month(), start.day(), end.day())
            } else {
                format!(
                    "{} 月 {} 日 – {} 月 {} 日",
                    start.month(),
                    start.day(),
                    end.month(),
                    end.day()
                )
            }
        }
        _ => format!("{} 年 {} 月", start.year(), start.month()),
    };
    let t = crate::dates::parse_day(today)?;
    Ok(Period {
        kind,
        start: fmt(start),
        end: fmt(end),
        label,
        prev_anchor: fmt(start - Duration::days(1)),
        next_anchor: fmt(end + Duration::days(1)),
        is_current: start <= t && t <= end,
    })
}

// ============ 统计 ============

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct DomainSlice {
    /// 领域 key（goal 的领域）或 track（学习 / 工作 / 生活）
    pub key: String,
    pub name: String,
    pub total: i64,
    pub done: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GoalSlice {
    pub goal_id: i64,
    pub title: String,
    pub total: i64,
    pub done: i64,
    /// 本期在这个目标上花的专注分钟，允许小数（与专注台同一口径）
    pub focus_minutes: f64,
}

/// 「下期调整」的原料：本期没做完的任务 + 上次延期原因。
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct DraftItem {
    pub plan_id: i64,
    pub title: String,
    pub end_date: String,
    pub priority: i64,
    pub goal_id: Option<i64>,
    pub overdue_days: i64,
    /// 最近一次延期的原因；没延过就是 None
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PeriodStats {
    pub start: String,
    pub end: String,
    /// 逾期按「今天和期末谁更早」算：已过去的周期看期末，本周期看今天
    pub as_of: String,
    pub planned: i64,
    pub done: i64,
    pub cancelled: i64,
    pub overdue: i64,
    pub postpone_tasks: i64,
    pub postpone_times: i64,
    /// 本期专注分钟，允许小数（与专注台同一口径）
    pub focus_minutes: f64,
    /// 完成率 %；本期没有任务时为 None（前端显示空态，不显示 0%）
    pub rate: Option<f64>,
    pub postpone_rate: Option<f64>,
    pub domains: Vec<DomainSlice>,
    pub goals: Vec<GoalSlice>,
    pub drafts: Vec<DraftItem>,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn track_name(track: &str) -> &str {
    match track {
        "study" => "学习",
        "work" => "工作",
        "life" => "生活",
        _ => "未分类",
    }
}

/// 一个周期的统计。**纯读**：不写库、不改状态，可以反复调。
pub fn stats_at(
    conn: &Connection,
    kind: &str,
    period_start: &str,
    as_of: &str,
) -> CmdResult<PeriodStats> {
    let kind = check_kind(kind)?;
    let (start, end) = period_of(&kind, period_start)?;
    let start_s = fmt(start);
    let end_s = fmt(end);
    // 逾期只看到今天为止：未来的周期不该预先“全部逾期”
    let cutoff = as_of.to_string();
    let cutoff = if cutoff.as_str() < end_s.as_str() {
        cutoff
    } else {
        end_s.clone()
    };

    // 叶子任务：有未删子任务的父任务不参与计数，否则父子各算一遍，分母永远偏大
    let mut stmt = conn.prepare(
        "SELECT p.id, p.title, p.status, p.end_date, p.priority, p.track, p.goal_id,
                g.title, d.key, d.name
         FROM Plan p
         LEFT JOIN Goal g ON g.id = p.goal_id AND g.deleted_at IS NULL
         LEFT JOIN Domain d ON d.id = g.domain_id AND d.deleted_at IS NULL
         WHERE p.deleted_at IS NULL
           AND p.end_date BETWEEN ?1 AND ?2
           AND NOT EXISTS (SELECT 1 FROM Plan c
                           WHERE c.parent_id = p.id AND c.deleted_at IS NULL)
         ORDER BY p.priority ASC, p.end_date ASC, p.id DESC",
    )?;
    let rows = stmt.query_map(params![start_s, end_s], |r| {
        Ok((
            r.get::<_, i64>(0)?,          // id
            r.get::<_, String>(1)?,       // title
            r.get::<_, String>(2)?,       // status
            r.get::<_, String>(3)?,       // end_date
            r.get::<_, i64>(4)?,          // priority
            r.get::<_, Option<String>>(5)?, // track
            r.get::<_, Option<i64>>(6)?,  // goal_id
            r.get::<_, Option<String>>(7)?, // goal title
            r.get::<_, Option<String>>(8)?, // domain key
            r.get::<_, Option<String>>(9)?, // domain name
        ))
    })?;

    let mut out = PeriodStats {
        start: start_s.clone(),
        end: end_s.clone(),
        as_of: cutoff.clone(),
        planned: 0,
        done: 0,
        cancelled: 0,
        overdue: 0,
        postpone_tasks: 0,
        postpone_times: 0,
        focus_minutes: 0.0,
        rate: None,
        postpone_rate: None,
        domains: Vec::new(),
        goals: Vec::new(),
        drafts: Vec::new(),
    };

    let mut domain_map: HashMap<String, (String, i64, i64)> = HashMap::new();
    let mut goal_map: HashMap<i64, (String, i64, i64)> = HashMap::new();
    let mut plan_ids: Vec<i64> = Vec::new();

    for row in rows {
        let (id, title, status, end_date, priority, track, goal_id, goal_title, dkey, dname) = row?;
        if status == "cancelled" {
            out.cancelled += 1;
            continue;
        }
        out.planned += 1;
        plan_ids.push(id);
        let done = status == "done";
        if done {
            out.done += 1;
        }
        if !done && end_date.as_str() <= cutoff.as_str() {
            out.overdue += 1;
        }

        // 领域：挂目标按目标的领域，没挂退回 track
        let (key, name) = match (dkey, dname) {
            (Some(k), Some(n)) => (k, n),
            _ => {
                let t = track.unwrap_or_default();
                (t.clone(), track_name(&t).to_string())
            }
        };
        let slot = domain_map.entry(key.clone()).or_insert((name, 0, 0));
        slot.1 += 1;
        if done {
            slot.2 += 1;
        }

        if let Some(gid) = goal_id {
            let gt = goal_title.unwrap_or_else(|| "（目标已删除）".into());
            let slot = goal_map.entry(gid).or_insert((gt, 0, 0));
            slot.1 += 1;
            if done {
                slot.2 += 1;
            }
        }

        // 草稿候选：没做完的。延期的原因后面批量补
        if !done && out.drafts.len() < MAX_DRAFTS {
            out.drafts.push(DraftItem {
                plan_id: id,
                title,
                end_date: end_date.clone(),
                priority,
                goal_id,
                overdue_days: 0,
                reason: None,
            });
        }
    }
    out.rate = if out.planned > 0 {
        Some(round1(out.done as f64 * 100.0 / out.planned as f64))
    } else {
        None
    };

    // 专注分钟：只统计本期内、focus 模式、未删除的记录。
    // 不做取整 —— 4.5 分钟就是 4.5 分钟，与专注台、今日页、计划行同一口径
    out.focus_minutes = conn.query_row(
        "SELECT COALESCE(SUM(duration), 0.0) FROM TimerRecord
         WHERE deleted_at IS NULL AND mode = 'focus'
           AND substr(start_time, 1, 10) BETWEEN ?1 AND ?2",
        params![start_s, end_s],
        |r| r.get(0),
    )?;

    // 延期：按「本期延过几次」统计。任务数用 DISTINCT，次数是事件条数
    let mut stmt = conn.prepare(
        "SELECT e.plan_id, COUNT(*), MAX(e.created_at)
         FROM PlanEvent e JOIN Plan p ON p.id = e.plan_id AND p.deleted_at IS NULL
         WHERE e.kind = 'postpone' AND substr(e.created_at, 1, 10) BETWEEN ?1 AND ?2
         GROUP BY e.plan_id",
    )?;
    let events = stmt.query_map(params![start_s, end_s], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
    })?;
    let mut reasons: HashMap<i64, (i64, Option<String>)> = HashMap::new();
    for e in events {
        let (pid, times, _latest) = e?;
        out.postpone_tasks += 1;
        out.postpone_times += times;
        reasons.insert(pid, (times, None));
    }
    // 最近一次延期原因：单独取，避免把上面的聚合写复杂
    for pid in reasons.keys().copied().collect::<Vec<_>>() {
        let reason: Option<String> = conn
            .query_row(
                "SELECT e.reason FROM PlanEvent e
                 JOIN Plan p ON p.id = e.plan_id AND p.deleted_at IS NULL
                 WHERE e.kind = 'postpone' AND e.plan_id = ?1
                   AND substr(e.created_at, 1, 10) BETWEEN ?2 AND ?3
                 ORDER BY e.created_at DESC, e.id DESC LIMIT 1",
                params![pid, start_s, end_s],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if let Some(slot) = reasons.get_mut(&pid) {
            slot.1 = reason;
        }
    }
    out.postpone_rate = if out.planned > 0 {
        Some(round1(out.postpone_tasks as f64 * 100.0 / out.planned as f64))
    } else {
        None
    };

    // 目标维度：任务数 / 完成数取自上面已扫过的那批任务，专注分钟单独按目标口径求和
    for (gid, (title, total, done)) in goal_map {
        out.goals.push(GoalSlice {
            goal_id: gid,
            title,
            total,
            done,
            focus_minutes: goal_focus(conn, gid, &start_s, &end_s)?,
        });
    }
    out.goals
        .sort_by(|a, b| b.total.cmp(&a.total).then(a.goal_id.cmp(&b.goal_id)));

    out.domains = domain_map
        .into_iter()
        .map(|(key, (name, total, done))| DomainSlice {
            key,
            name,
            total,
            done,
        })
        .collect();
    out.domains
        .sort_by(|a, b| b.total.cmp(&a.total).then(a.key.cmp(&b.key)));

    // 草稿补上「逾期几天」和上次延期原因
    if let Ok(t) = crate::dates::parse_day(&cutoff) {
        for d in out.drafts.iter_mut() {
            if let Ok(ed) = crate::dates::parse_day(&d.end_date) {
                d.overdue_days = (t - ed).num_days().max(0);
            }
            d.reason = reasons.get(&d.plan_id).and_then(|(_, r)| r.clone());
        }
    }

    Ok(out)
}

/// 目标在本期内的专注分钟（任务通过 goal_id 或所属项目挂上来，与目标详情口径一致）。
fn goal_focus(conn: &Connection, goal_id: i64, start: &str, end: &str) -> CmdResult<f64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(r.duration), 0.0) FROM TimerRecord r
         JOIN Plan t ON t.id = r.plan_id
         WHERE r.deleted_at IS NULL AND r.mode = 'focus'
           AND substr(r.start_time, 1, 10) BETWEEN ?1 AND ?2
           AND t.deleted_at IS NULL
           AND (t.goal_id = ?3 OR t.project_id IN
                (SELECT id FROM Path pt WHERE pt.goal_id = ?3 AND pt.deleted_at IS NULL))",
        params![start, end, goal_id],
        |r| r.get(0),
    )?)
}

// ============ 复盘记录 ============

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Retro {
    pub id: i64,
    pub kind: String,
    pub period_start: String,
    pub period_end: String,
    pub good: String,
    pub blockers: String,
    pub next_steps: String,
    pub mood: Option<i64>,
    /// 生成时的统计快照（JSON 字符串），前端解析后展示
    pub auto_stats: Option<String>,
    pub created_at: String,
    pub updated_at: Option<String>,
}

fn row_to_retro(r: &rusqlite::Row) -> rusqlite::Result<Retro> {
    Ok(Retro {
        id: r.get(0)?,
        kind: r.get(1)?,
        period_start: r.get(2)?,
        period_end: r.get(3)?,
        good: r.get(4)?,
        blockers: r.get(5)?,
        next_steps: r.get(6)?,
        mood: r.get(7)?,
        auto_stats: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

const RETRO_COLS: &str = "id, kind, period_start, period_end, good, blockers, next_steps, mood, \
                          auto_stats, created_at, updated_at";

fn find_retro(conn: &Connection, kind: &str, period_start: &str) -> CmdResult<Option<Retro>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {RETRO_COLS} FROM Retro
                 WHERE kind = ?1 AND period_start = ?2 AND deleted_at IS NULL"
            ),
            params![kind, period_start],
            row_to_retro,
        )
        .optional()?)
}

#[derive(Debug, Deserialize, Default)]
pub struct RetroInput {
    pub kind: String,
    /// 周期里任意一天，后端按周期类型贴到首日
    pub period_start: String,
    pub good: Option<String>,
    pub blockers: Option<String>,
    pub next_steps: Option<String>,
    pub mood: Option<i64>,
    /// 是否重算快照：默认「没有快照才生成」，已有就保留当时的判断
    pub recalc: Option<bool>,
}

fn check_mood(mood: Option<i64>) -> CmdResult<Option<i64>> {
    match mood {
        None => Ok(None),
        Some(m) if (1..=5).contains(&m) => Ok(Some(m)),
        Some(_) => Err(AppError("心情只能是 1–5".into())),
    }
}

pub fn save_retro(db: &Db, input: RetroInput, as_of: &str) -> CmdResult<Retro> {
    let kind = check_kind(&input.kind)?;
    let (start, end) = period_of(&kind, &input.period_start)?;
    let start_s = fmt(start);
    let end_s = fmt(end);
    let mood = check_mood(input.mood)?;
    let now = now_iso();

    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let existing = find_retro(&conn, &kind, &start_s)?;
    let want_snapshot = input.recalc.unwrap_or(false) || existing.is_none();
    let snapshot = if want_snapshot {
        Some(serde_json::to_string(&stats_at(&conn, &kind, &start_s, as_of)?).unwrap_or_default())
    } else {
        existing.as_ref().and_then(|r| r.auto_stats.clone())
    };

    let id = match existing {
        Some(old) => {
            conn.execute(
                "UPDATE Retro SET period_end = ?1, good = ?2, blockers = ?3, next_steps = ?4,
                        mood = ?5, auto_stats = ?6, updated_at = ?7
                 WHERE id = ?8",
                params![
                    end_s,
                    input.good.unwrap_or(old.good),
                    input.blockers.unwrap_or(old.blockers),
                    input.next_steps.unwrap_or(old.next_steps),
                    mood.or(old.mood),
                    snapshot,
                    now,
                    old.id
                ],
            )?;
            old.id
        }
        None => {
            conn.execute(
                "INSERT INTO Retro(kind, period_start, period_end, good, blockers, next_steps,
                                   mood, auto_stats, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    kind,
                    start_s,
                    end_s,
                    input.good.unwrap_or_default(),
                    input.blockers.unwrap_or_default(),
                    input.next_steps.unwrap_or_default(),
                    mood,
                    snapshot,
                    now
                ],
            )?;
            conn.last_insert_rowid()
        }
    };

    conn.query_row(
        &format!("SELECT {RETRO_COLS} FROM Retro WHERE id = ?1"),
        params![id],
        row_to_retro,
    )
    .map_err(Into::into)
}

// ============ 下期调整 ============

#[derive(Debug, Deserialize)]
pub struct DraftCreate {
    pub plan_id: i64,
    /// 想改的标题（留空沿用原标题）
    pub title: Option<String>,
    pub priority: Option<i64>,
    pub goal_id: Option<i64>,
    pub estimate_minutes: Option<i64>,
    /// 顺延到的截止日；不传用下期末日
    pub end_date: Option<String>,
}

/// 把勾选的草稿建成下期的任务。**只建用户勾过的**，一条不传就是一条不建。
/// 返回新建条数，前端据此提示「已加到下期」。
pub fn apply_drafts(db: &Db, kind: &str, period_start: &str, items: Vec<DraftCreate>) -> CmdResult<i64> {
    let kind = check_kind(kind)?;
    let (start, _) = period_of(&kind, period_start)?;
    let (next_start, next_end) = match kind.as_str() {
        "day" => (start + Duration::days(1), start + Duration::days(1)),
        "week" => {
            let s = start + Duration::days(7);
            (s, crate::dates::week_end(s))
        }
        _ => {
            let s = next_month_start(start)?;
            (s, next_month_end(s)?)
        }
    };
    let mut created = 0;
    for it in items {
        let title = it.title.unwrap_or_else(|| {
            // 标题兜底：从库里取原标题，取不到就跳过这条
            String::new()
        });
        let title = if title.trim().is_empty() {
            let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
            let old: Option<String> = conn
                .query_row(
                    "SELECT title FROM Plan WHERE id = ?1 AND deleted_at IS NULL",
                    params![it.plan_id],
                    |r| r.get(0),
                )
                .optional()?;
            match old {
                Some(t) => t,
                None => continue, // 原任务已删，草稿就作废
            }
        } else {
            title
        };
        let end = it.end_date.unwrap_or_else(|| fmt(next_end));
        create_plan(
            db,
            PlanCreate {
                title,
                start_date: Some(fmt(next_start)),
                end_date: Some(end),
                priority: it.priority,
                goal_id: it.goal_id,
                estimate_minutes: it.estimate_minutes,
                ..Default::default()
            },
        )?;
        created += 1;
    }
    Ok(created)
}

fn next_month_start(first: NaiveDate) -> CmdResult<NaiveDate> {
    let d = if first.month() == 12 {
        NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)
    };
    d.ok_or_else(|| AppError("下个月的第一天算不出来".into()))
}

fn next_month_end(first: NaiveDate) -> CmdResult<NaiveDate> {
    let n = next_month_start(first)?;
    Ok(next_month_start(n)? - Duration::days(1))
}

// ============ 热力图 ============

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct HeatDay {
    pub date: String,
    /// 当天完成的任务数
    pub done: i64,
    /// 当天专注分钟，允许小数
    pub focus_minutes: f64,
}

/// 近 `days` 天的每日完成数与专注分钟，缺数据的日期补 0（热力图不能有空洞）。
pub fn heatmap_at(conn: &Connection, today: &str, days: i64) -> CmdResult<Vec<HeatDay>> {
    let days = days.clamp(7, 400);
    let end = crate::dates::parse_day(today)?;
    let start = end - Duration::days(days - 1);
    let start_s = fmt(start);
    let end_s = fmt(end);

    let mut done_map: HashMap<String, i64> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT substr(done_at, 1, 10) AS d, COUNT(*) FROM Plan
         WHERE deleted_at IS NULL AND status = 'done' AND done_at IS NOT NULL
           AND substr(done_at, 1, 10) BETWEEN ?1 AND ?2
         GROUP BY d",
    )?;
    let rows = stmt.query_map(params![start_s, end_s], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (d, n) = row?;
        done_map.insert(d, n);
    }

    let mut focus_map: HashMap<String, f64> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT substr(start_time, 1, 10) AS d, COALESCE(SUM(duration), 0.0) FROM TimerRecord
         WHERE deleted_at IS NULL AND mode = 'focus'
           AND substr(start_time, 1, 10) BETWEEN ?1 AND ?2
         GROUP BY d",
    )?;
    let rows = stmt.query_map(params![start_s, end_s], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
    })?;
    for row in rows {
        let (d, n) = row?;
        focus_map.insert(d, n);
    }

    let mut out = Vec::new();
    let mut cur = start;
    while cur <= end {
        let key = fmt(cur);
        out.push(HeatDay {
            done: done_map.get(&key).copied().unwrap_or(0),
            focus_minutes: focus_map.get(&key).copied().unwrap_or(0.0),
            date: key,
        });
        cur += Duration::days(1);
    }
    Ok(out)
}

// ============ 命令 ============

#[tauri::command]
pub fn retro_period(db: State<Db>, kind: String, anchor: String) -> CmdResult<Period> {
    let _ = &db;
    period_at(&kind, &anchor, &today())
}

#[tauri::command]
pub fn retro_stats(db: State<Db>, kind: String, period_start: String) -> CmdResult<PeriodStats> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    stats_at(&conn, &kind, &period_start, &today())
}

#[tauri::command]
pub fn retro_get(
    db: State<Db>,
    kind: String,
    period_start: String,
) -> CmdResult<Option<Retro>> {
    let kind = check_kind(&kind)?;
    let (start, _) = period_of(&kind, &period_start)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    find_retro(&conn, &kind, &fmt(start))
}

#[tauri::command]
pub fn retro_list(
    db: State<Db>,
    kind: Option<String>,
    limit: Option<i64>,
) -> CmdResult<Vec<Retro>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let limit = limit.unwrap_or(30).clamp(1, 200);
    let mut sql = format!("SELECT {RETRO_COLS} FROM Retro WHERE deleted_at IS NULL");
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(k) = kind.filter(|k| !k.is_empty() && k != "all") {
        sql.push_str(" AND kind = ?");
        args.push(rusqlite::types::Value::Text(check_kind(&k)?));
    }
    sql.push_str(" ORDER BY period_start DESC, id DESC LIMIT ?");
    args.push(rusqlite::types::Value::Integer(limit));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), row_to_retro)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[tauri::command]
pub fn retro_save(db: State<Db>, input: RetroInput) -> CmdResult<Retro> {
    save_retro(db.inner(), input, &today())
}

#[tauri::command]
pub fn retro_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let n = conn.execute(
        "UPDATE Retro SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now_iso(), id],
    )?;
    if n == 0 {
        return Err(AppError("这条复盘已经不在了".into()));
    }
    Ok(())
}

#[tauri::command]
pub fn retro_apply_drafts(
    db: State<Db>,
    kind: String,
    period_start: String,
    items: Vec<DraftCreate>,
) -> CmdResult<i64> {
    apply_drafts(db.inner(), &kind, &period_start, items)
}

#[tauri::command]
pub fn stats_heatmap(db: State<Db>, days: Option<i64>) -> CmdResult<Vec<HeatDay>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    heatmap_at(&conn, &today(), days.unwrap_or(182))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{apply_status, create_plan, Plan, PlanCreate};
    use crate::commands::timer::{create_record, TimerCreate};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-retro-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn add(db: &Db, title: &str, start: &str, end: &str) -> Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                start_date: Some(start.into()),
                end_date: Some(end.into()),
                ..Default::default()
            },
        )
        .unwrap()
    }

    fn add_child(db: &Db, title: &str, parent: i64, end: &str) -> Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some(end.into()),
                parent_id: Some(parent),
                ..Default::default()
            },
        )
        .unwrap()
    }

    fn done(db: &Db, id: i64) {
        let conn = db.0.lock().unwrap();
        apply_status(&conn, id, "done").unwrap();
    }

    /// 完成时间是写死的：`done()` 用「此刻」，而热力图按 done_at 的日期归档，
    /// 过了那天测试就会失配（12-05 写的用例，12-06 跑就挂了）。
    fn done_on(db: &Db, id: i64, at: &str) {
        let conn = db.0.lock().unwrap();
        conn.execute(
            "UPDATE Plan SET status = 'done', done_at = ?2 WHERE id = ?1",
            params![id, at],
        )
        .unwrap();
    }

    fn add_event(db: &Db, plan_id: i64, kind: &str, reason: &str, at: &str) {
        let conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO PlanEvent(plan_id, kind, from_value, to_value, reason, created_at)
             VALUES(?1, ?2, NULL, NULL, ?3, ?4)",
            params![plan_id, kind, reason, at],
        )
        .unwrap();
    }

    fn add_focus(db: &Db, plan_id: Option<i64>, date: &str, minutes: i64, mode: &str) {
        create_record(
            db,
            TimerCreate {
                start_time: format!("{date}T10:00:00+08:00"),
                end_time: format!("{date}T10:{minutes:02}:00+08:00"),
                duration: minutes as f64,
                mode: mode.into(),
                plan_id,
                note: None,
            },
        )
        .unwrap();
    }

    // ---------- 周期 ----------

    #[test]
    fn period_of_snaps_by_kind() {
        assert_eq!(
            period_of("day", "2026-12-05").unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 12, 5).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()
            )
        );
        // 周：周三落在 11-30 ~ 12-06
        assert_eq!(
            period_of("week", "2026-12-02").unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 6).unwrap()
            )
        );
        // 月：12 月最后一天是 31 号
        assert_eq!(
            period_of("month", "2026-12-15").unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
            )
        );
        // 2 月（2026 非闰年）
        assert_eq!(
            period_of("month", "2026-02-10").unwrap().1,
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
        );
        assert!(period_of("year", "2026-12-05").is_err());
    }

    #[test]
    fn period_carries_neighbors_and_current_flag() {
        let p = period_at("week", "2026-12-02", "2026-12-05").unwrap();
        assert_eq!(p.start, "2026-11-30");
        assert_eq!(p.end, "2026-12-06");
        assert_eq!(p.prev_anchor, "2026-11-29");
        assert_eq!(p.next_anchor, "2026-12-07");
        assert!(p.is_current);
        assert_eq!(p.label, "11 月 30 日 – 12 月 6 日");

        // 上一期再看一眼：月底换月，标题要带上月份
        let prev = period_at("week", &p.prev_anchor, "2026-12-05").unwrap();
        assert_eq!(prev.end, "2026-11-29");
        assert!(!prev.is_current);

        let m = period_at("month", "2026-12-31", "2026-12-05").unwrap();
        assert_eq!(m.label, "2026 年 12 月");
        assert_eq!(m.next_anchor, "2027-01-01");
    }

    // ---------- 统计 ----------

    #[test]
    fn stats_counts_leaf_tasks_only() {
        let (db, dir) = temp_db("leaf");
        let parent = add(&db, "父任务", "2026-12-01", "2026-12-06");
        add_child(&db, "子任务一", parent.id, "2026-12-06");
        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        // 父任务有子任务 → 只算子任务一条
        assert_eq!(s.planned, 1);
        assert_eq!(s.done, 0);
        assert_eq!(s.rate, Some(0.0));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stats_skip_cancelled_from_denominator() {
        let (db, dir) = temp_db("cancel");
        let a = add(&db, "要做的", "2026-12-01", "2026-12-05");
        let b = add(&db, "放弃的", "2026-12-01", "2026-12-05");
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, b.id, "cancelled").unwrap();
        }
        done(&db, a.id);
        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        assert_eq!(s.cancelled, 1);
        assert_eq!(s.planned, 1);
        assert_eq!(s.done, 1);
        assert_eq!(s.rate, Some(100.0));
        // 取消的也不算逾期
        assert_eq!(s.overdue, 0);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_period_has_no_rate() {
        let (db, dir) = temp_db("empty");
        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        assert_eq!(s.planned, 0);
        assert_eq!(s.rate, None);
        assert_eq!(s.postpone_rate, None);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn overdue_uses_earlier_of_today_and_period_end() {
        let (db, dir) = temp_db("overdue");
        // 11-30 那周里 12-03 到期，一直没做完
        add(&db, "上期没做完", "2026-11-30", "2026-12-03");
        let conn = db.0.lock().unwrap();
        // 回头看这一周：看期末（12-06），12-03 到期未完成 → 逾期
        let past = stats_at(&conn, "week", "2026-12-02", "2026-12-20").unwrap();
        assert_eq!(past.planned, 1);
        assert_eq!(past.overdue, 1);
        // 还在这一周里、今天 12-04 已过截止 → 逾期
        let mid = stats_at(&conn, "week", "2026-12-02", "2026-12-04").unwrap();
        assert_eq!(mid.overdue, 1);
        // 同一周但今天才 12-01，任务 12-03 才到期 → 不能提前算逾期
        let early = stats_at(&conn, "week", "2026-12-02", "2026-12-01").unwrap();
        assert_eq!(early.overdue, 0);
        drop(conn);

        // 未来的周期里 12-13 到期的任务，今天 12-05 看：计划数算上，逾期为 0
        add(&db, "下下周到期", "2026-12-08", "2026-12-13");
        let conn = db.0.lock().unwrap();
        let future = stats_at(&conn, "week", "2026-12-08", "2026-12-05").unwrap();
        assert_eq!(future.planned, 1);
        assert_eq!(future.overdue, 0);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn postpone_counts_distinct_tasks_and_total_times() {
        let (db, dir) = temp_db("postpone");
        let a = add(&db, "延了两次", "2026-12-01", "2026-12-05");
        add(&db, "没延", "2026-12-01", "2026-12-05");
        add_event(&db, a.id, "postpone", "等客户", "2026-12-02T09:00:00+08:00");
        add_event(&db, a.id, "postpone", "还在等", "2026-12-03T09:00:00+08:00");
        // 期外的事件不算
        add_event(&db, a.id, "postpone", "上周的", "2026-11-28T09:00:00+08:00");

        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        assert_eq!(s.planned, 2);
        assert_eq!(s.postpone_tasks, 1);
        assert_eq!(s.postpone_times, 2);
        assert_eq!(s.postpone_rate, Some(50.0));
        // 草稿带上最近一次原因
        assert_eq!(s.drafts.len(), 2);
        let d = s.drafts.iter().find(|d| d.plan_id == a.id).unwrap();
        assert_eq!(d.reason.as_deref(), Some("还在等"));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn focus_minutes_ignore_rest_out_of_range_and_deleted() {
        let (db, dir) = temp_db("focus");
        let p = add(&db, "写方案", "2026-12-01", "2026-12-06");
        add_focus(&db, Some(p.id), "2026-12-02", 25, "focus");
        add_focus(&db, Some(p.id), "2026-12-03", 30, "focus");
        add_focus(&db, Some(p.id), "2026-12-03", 5, "rest");
        add_focus(&db, None, "2026-12-20", 40, "focus");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE TimerRecord SET deleted_at = '2026-12-03T00:00:00+08:00'
                 WHERE duration = 30",
                [],
            )
            .unwrap();
        }
        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        assert_eq!(s.focus_minutes, 25.0);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn domains_fall_back_to_track_when_no_goal() {
        let (db, dir) = temp_db("domains");
        // 没挂目标：按方向（track）归组。新建计划的方向默认是 study
        add(&db, "学保险法", "2026-12-01", "2026-12-05");
        create_plan(
            &db,
            PlanCreate {
                title: "改客户方案".into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-05".into()),
                track: Some("work".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        assert_eq!(s.domains.len(), 2);
        let study = s.domains.iter().find(|d| d.key == "study").unwrap();
        assert_eq!(study.name, "学习");
        assert_eq!(study.total, 1);
        let work = s.domains.iter().find(|d| d.key == "work").unwrap();
        assert_eq!(work.name, "工作");
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn domains_use_goal_domain_when_attached() {
        let (db, dir) = temp_db("domains-goal");
        let goal_id = {
            // 0011 已预置六个领域，直接用「健康」那条
            let conn = db.0.lock().unwrap();
            let domain_id: i64 = conn
                .query_row("SELECT id FROM Domain WHERE key = 'health'", [], |r| r.get(0))
                .unwrap();
            drop(conn);
            let g = crate::commands::goal::save_goal(
                &db,
                crate::commands::goal::GoalInput {
                    id: None,
                    title: "每周三次运动".into(),
                    why: None,
                    period: "month".into(),
                    period_start: Some("2026-12-01".into()),
                    period_end: None,
                    domain_id: Some(domain_id),
                    priority: None,
                    status: None,
                    progress: None,
                    note: None,
                },
            )
            .unwrap();
            g.id
        };
        create_plan(
            &db,
            PlanCreate {
                title: "跑步 5 公里".into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-05".into()),
                track: Some("work".into()),
                goal_id: Some(goal_id),
                ..Default::default()
            },
        )
        .unwrap();
        let conn = db.0.lock().unwrap();
        let s = stats_at(&conn, "week", "2026-12-02", "2026-12-07").unwrap();
        // 挂了目标就按目标的领域，而不是 track
        assert_eq!(s.domains.len(), 1);
        assert_eq!(s.domains[0].key, "health");
        assert_eq!(s.domains[0].name, "健康");
        // 目标维度也要有这条
        assert_eq!(s.goals.len(), 1);
        assert_eq!(s.goals[0].title, "每周三次运动");
        assert_eq!(s.goals[0].total, 1);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---------- 复盘记录 ----------

    fn input(kind: &str, start: &str) -> RetroInput {
        RetroInput {
            kind: kind.into(),
            period_start: start.into(),
            ..Default::default()
        }
    }

    #[test]
    fn save_creates_then_updates_the_same_row() {
        let (db, dir) = temp_db("save");
        let first = save_retro(
            &db,
            RetroInput {
                good: Some("这周把方案交了".into()),
                mood: Some(4),
                ..input("week", "2026-12-02")
            },
            "2026-12-07",
        )
        .unwrap();
        assert_eq!(first.period_start, "2026-11-30");
        assert_eq!(first.period_end, "2026-12-06");
        assert!(first.auto_stats.is_some());

        let second = save_retro(
            &db,
            RetroInput {
                blockers: Some("客户资料迟迟不到位".into()),
                ..input("week", "2026-12-04")
            },
            "2026-12-07",
        )
        .unwrap();
        assert_eq!(second.id, first.id, "同一周期应该更新而不是新建");
        assert_eq!(second.good, "这周把方案交了");
        assert_eq!(second.blockers, "客户资料迟迟不到位");
        assert_eq!(second.mood, Some(4), "没传的字段不能被清空");
        assert!(second.updated_at.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn snapshot_is_kept_until_recalc() {
        let (db, dir) = temp_db("snapshot");
        let first = save_retro(&db, input("week", "2026-12-02"), "2026-12-07").unwrap();
        let before: serde_json::Value = serde_json::from_str(first.auto_stats.as_ref().unwrap()).unwrap();
        assert_eq!(before["planned"], 0);

        // 事后补录一条任务：不重算，快照保持当时的 0
        add(&db, "后来补的", "2026-12-01", "2026-12-05");
        let kept = save_retro(
            &db,
            RetroInput {
                good: Some("补一句".into()),
                ..input("week", "2026-12-02")
            },
            "2026-12-07",
        )
        .unwrap();
        let kept_json: serde_json::Value = serde_json::from_str(kept.auto_stats.as_ref().unwrap()).unwrap();
        assert_eq!(kept_json["planned"], 0, "不重算就不该动快照");

        // 显式重算：跟着最新数据走
        let recalced = save_retro(
            &db,
            RetroInput {
                recalc: Some(true),
                ..input("week", "2026-12-02")
            },
            "2026-12-07",
        )
        .unwrap();
        let re_json: serde_json::Value = serde_json::from_str(recalced.auto_stats.as_ref().unwrap()).unwrap();
        assert_eq!(re_json["planned"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mood_out_of_range_is_rejected() {
        let (db, dir) = temp_db("mood");
        let bad = save_retro(
            &db,
            RetroInput {
                mood: Some(6),
                ..input("day", "2026-12-05")
            },
            "2026-12-05",
        );
        assert!(bad.unwrap_err().0.contains("心情"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_is_soft_and_allows_a_fresh_one() {
        let (db, dir) = temp_db("delete");
        let first = save_retro(&db, input("day", "2026-12-05"), "2026-12-05").unwrap();
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE Retro SET deleted_at = ?1 WHERE id = ?2",
                params![now_iso(), first.id],
            )
            .unwrap();
        }
        let again = save_retro(&db, input("day", "2026-12-05"), "2026-12-05").unwrap();
        assert_ne!(again.id, first.id, "软删之后重写应该是新一行");
        let conn = db.0.lock().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM Retro", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_filters_by_kind_and_sorts_recent_first() {
        let (db, dir) = temp_db("list");
        save_retro(&db, input("week", "2026-11-25"), "2026-12-07").unwrap();
        save_retro(&db, input("week", "2026-12-02"), "2026-12-07").unwrap();
        save_retro(&db, input("month", "2026-12-05"), "2026-12-07").unwrap();
        {
            let conn = db.0.lock().unwrap();
            let sql = format!(
                "SELECT {RETRO_COLS} FROM Retro WHERE deleted_at IS NULL AND kind = 'week'
                 ORDER BY period_start DESC"
            );
            let mut stmt = conn.prepare(&sql).unwrap();
            let rows = stmt.query_map([], row_to_retro).unwrap();
            let v: Vec<Retro> = rows.map(|r| r.unwrap()).collect();
            assert_eq!(v.len(), 2);
            assert_eq!(v[0].period_start, "2026-11-30");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---------- 下期调整 ----------

    #[test]
    fn apply_drafts_writes_into_next_period() {
        let (db, dir) = temp_db("drafts");
        let old = add(&db, "没写完的方案", "2026-12-01", "2026-12-04");
        let created = apply_drafts(
            &db,
            "week",
            "2026-12-02",
            vec![DraftCreate {
                plan_id: old.id,
                title: None,
                priority: Some(1),
                goal_id: None,
                estimate_minutes: Some(45),
                end_date: None,
            }],
        )
        .unwrap();
        assert_eq!(created, 1);
        let conn = db.0.lock().unwrap();
        let (start, end, title): (String, String, String) = conn
            .query_row(
                "SELECT start_date, end_date, title FROM Plan WHERE id <> ?1 AND deleted_at IS NULL",
                params![old.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        // 下期是 12-07 ~ 12-13
        assert_eq!(start, "2026-12-07");
        assert_eq!(end, "2026-12-13");
        assert_eq!(title, "没写完的方案");
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_drafts_skips_deleted_source() {
        let (db, dir) = temp_db("drafts-gone");
        let old = add(&db, "被删掉的", "2026-12-01", "2026-12-04");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE Plan SET deleted_at = ?1 WHERE id = ?2",
                params![now_iso(), old.id],
            )
            .unwrap();
        }
        let created = apply_drafts(
            &db,
            "day",
            "2026-12-05",
            vec![DraftCreate {
                plan_id: old.id,
                title: None,
                priority: None,
                goal_id: None,
                estimate_minutes: None,
                end_date: None,
            }],
        )
        .unwrap();
        assert_eq!(created, 0, "原任务已删就该跳过，不能凭空建一条");
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---------- 热力图 ----------

    #[test]
    fn heatmap_fills_every_day_in_range() {
        let (db, dir) = temp_db("heatmap");
        let p = add(&db, "做完了的", "2026-12-01", "2026-12-05");
        done_on(&db, p.id, "2026-12-05T10:00:00+08:00");
        add_focus(&db, Some(p.id), "2026-12-03", 50, "focus");
        let conn = db.0.lock().unwrap();
        let days = heatmap_at(&conn, "2026-12-05", 7).unwrap();
        assert_eq!(days.len(), 7);
        assert_eq!(days[0].date, "2026-11-29");
        assert_eq!(days[6].date, "2026-12-05");
        // 今天完成 1 条
        assert_eq!(days[6].done, 1);
        // 12-03 那天专注 50 分钟，其余补 0
        let d3 = days.iter().find(|d| d.date == "2026-12-03").unwrap();
        assert_eq!(d3.focus_minutes, 50.0);
        assert_eq!(days[0].focus_minutes, 0.0);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fractional_focus_minutes_are_kept_everywhere() {
        // 前端传的是浮点分钟，SQLite 按 REAL 存；SUM 之后仍是 REAL。
        // 所有读口都按 f64 取，12.5 分钟在计划行、复盘、热力图里都应是 12.5，
        // 不能被哪一处偷偷四舍五入成 13 —— 那正是「4.5 分钟 vs 5 分」的来源。
        let (db, dir) = temp_db("frac");
        let p = add(&db, "看书", "2026-12-02", "2026-12-02");
        create_record(
            &db,
            TimerCreate {
                plan_id: Some(p.id),
                start_time: "2026-12-02T09:00:00+08:00".into(),
                end_time: "2026-12-02T09:12:30+08:00".into(),
                duration: 12.5,
                mode: "focus".into(),
                note: None,
            },
        )
        .unwrap();

        let plans = crate::commands::plan::list_plans_with(
            &db, None, None, None, None, None, None, None,
        )
        .unwrap();
        let row = plans.iter().find(|x| x.id == p.id).unwrap();
        assert_eq!(row.focus_minutes, 12.5);

        let conn = db.0.lock().unwrap();
        let stats = stats_at(&conn, "week", "2026-12-02", "2026-12-05").unwrap();
        assert_eq!(stats.focus_minutes, 12.5);
        let heat = heatmap_at(&conn, "2026-12-02", 7).unwrap();
        let day = heat.iter().find(|h| h.date == "2026-12-02").unwrap();
        assert_eq!(day.focus_minutes, 12.5);
        let _ = std::fs::remove_dir_all(dir);
    }
}
