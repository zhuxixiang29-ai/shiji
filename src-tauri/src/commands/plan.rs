//! 学习计划中心（0.3.0 P1）：单一 Plan 表，手动增删改查 + 今日计划。
//! 周次在写入时由 start_date 推导并落库，查询不再临时计算。
//!
//! 0.11.0 起 Plan 也是一棵树（父任务 → 子任务，只两级），并带上执行跟踪：
//! 进度、预计耗时、延期记录、累计专注。统计口径都写在 SQL 里，前端不再各算一套。

use super::goal;
use super::tag::{self, Tag};
use crate::dates::{monday_of, parse_day, week_end};
use crate::db::{now_iso, today, AppError, CmdResult, Db};
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

/// 计划行的全部列（含派生列）。表别名固定为 `p`，派生列只读。
///
/// 派生列：
/// - focus_minutes：这条计划累计专注分钟（TimerRecord 里 mode='focus' 的求和）
/// - child_total / child_done：子任务数与已完成数
/// - postpone_count：延期次数（PlanEvent 里 kind='postpone' 的条数）
///
/// 放在 SQL 里而不是前端拼，是为了让「列表里的数」和「详情里的数」永远同源。
pub const PLAN_COLS: &str = "p.id, p.title, p.content, p.start_date, p.end_date, p.status, \
     p.priority, p.note, p.week_start, p.source, p.source_batch, p.done_at, p.ord, \
     p.created_at, p.updated_at, p.track, p.goal_id, p.project_id, p.parent_id, p.progress, \
     p.estimate_minutes, \
     (SELECT COALESCE(SUM(r.duration), 0.0) FROM TimerRecord r \
        WHERE r.plan_id = p.id AND r.mode = 'focus' AND r.deleted_at IS NULL), \
     (SELECT COUNT(*) FROM Plan c WHERE c.parent_id = p.id AND c.deleted_at IS NULL), \
     (SELECT COUNT(*) FROM Plan c WHERE c.parent_id = p.id AND c.deleted_at IS NULL \
        AND c.status = 'done'), \
     (SELECT COUNT(*) FROM PlanEvent e WHERE e.plan_id = p.id AND e.kind = 'postpone')";

/// 三方向：学习 / 工作 / 生活。配色在前端令牌里，这里只管合法值。
pub const TRACKS: &[&str] = &["study", "work", "life"];

/// 任务状态。延期不在其中 —— 它是 end_date 与今天比出来的，见 `Plan::overdue`。
pub const STATUSES: &[&str] = &["todo", "doing", "done", "cancelled"];

pub fn check_track(track: &str) -> CmdResult<String> {
    if TRACKS.contains(&track) {
        Ok(track.to_string())
    } else {
        Err(AppError("方向只能是 study（学习）、work（工作）、life（生活）".into()))
    }
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Plan {
    pub id: i64,
    pub title: String,
    pub content: Option<String>,
    pub start_date: String,
    pub end_date: String,
    pub status: String,
    pub priority: i64,
    pub note: Option<String>,
    pub week_start: String,
    pub source: String,
    pub source_batch: Option<String>,
    pub done_at: Option<String>,
    pub ord: i64,
    pub created_at: String,
    pub updated_at: Option<String>,
    /// study / work / life
    pub track: String,
    /// 挂到的目标（可以直接挂，也可以经由项目挂在目标下）
    pub goal_id: Option<i64>,
    /// 挂到的项目（Path）
    pub project_id: Option<i64>,
    /// 父任务；None = 这条就是顶层任务
    pub parent_id: Option<i64>,
    /// 进度 0–100。有子任务时由子任务完成度回写
    pub progress: i64,
    /// 预计耗时（分钟）
    pub estimate_minutes: Option<i64>,
    /// 累计专注分钟（只读）
    pub focus_minutes: f64,
    /// 子任务数 / 已完成子任务数（只读）
    pub child_total: i64,
    pub child_done: i64,
    /// 延期次数（只读）
    pub postpone_count: i64,
    /// 挂着的标签，按「父在前、子紧随」排好
    pub tags: Vec<Tag>,
}

#[derive(Debug, Deserialize, Default)]
pub struct PlanCreate {
    pub title: String,
    pub content: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub priority: Option<i64>,
    pub note: Option<String>,
    pub track: Option<String>,
    /// 标签 id；不传等于不挂标签
    pub tags: Option<Vec<i64>>,
    /// 目标 id；0 或不传等于不挂
    pub goal_id: Option<i64>,
    /// 项目 id；0 或不传等于不挂
    pub project_id: Option<i64>,
    /// 父任务 id；挂了就是子任务（只允许两级）
    pub parent_id: Option<i64>,
    /// 预计耗时（分钟）
    pub estimate_minutes: Option<i64>,
    /// 初始进度；不传按 0
    pub progress: Option<i64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct PlanUpdate {
    pub id: i64,
    pub title: Option<String>,
    pub content: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub priority: Option<i64>,
    pub note: Option<String>,
    pub track: Option<String>,
    pub tags: Option<Vec<i64>>,
    /// 目标 id；0 表示摘掉，不传表示不改
    pub goal_id: Option<i64>,
    /// 项目 id；0 表示摘掉，不传表示不改
    pub project_id: Option<i64>,
    /// 直接改状态；与 plan_set_status 同一套校验
    pub status: Option<String>,
    /// 进度；有子任务时忽略（由子任务决定）
    pub progress: Option<i64>,
    /// 预计耗时；0 表示清空
    pub estimate_minutes: Option<i64>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct PlanStats {
    pub total: i64,
    pub todo: i64,
    pub doing: i64,
    pub done: i64,
    pub cancelled: i64,
    pub overdue: i64,
    pub today_pending: i64,
    pub week_pending: i64,
}

pub(crate) fn row_to_plan(r: &rusqlite::Row) -> rusqlite::Result<Plan> {
    Ok(Plan {
        id: r.get(0)?,
        title: r.get(1)?,
        content: r.get(2)?,
        start_date: r.get(3)?,
        end_date: r.get(4)?,
        status: r.get(5)?,
        priority: r.get(6)?,
        note: r.get(7)?,
        week_start: r.get(8)?,
        source: r.get(9)?,
        source_batch: r.get(10)?,
        done_at: r.get(11)?,
        ord: r.get(12)?,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
        track: r.get(15)?,
        goal_id: r.get(16)?,
        project_id: r.get(17)?,
        parent_id: r.get(18)?,
        progress: r.get(19)?,
        estimate_minutes: r.get(20)?,
        focus_minutes: r.get(21)?,
        child_total: r.get(22)?,
        child_done: r.get(23)?,
        postpone_count: r.get(24)?,
        tags: Vec::new(),
    })
}

/// 取一条计划并把标签带上（列表与新建/编辑后的返回都要完整对象）。
fn get_plan_with_tags(conn: &Connection, id: i64) -> CmdResult<Plan> {
    let mut plan = get_plan(conn, id)?;
    plan.tags = tag::tags_of_plans(conn, &[id])?.remove(&id).unwrap_or_default();
    Ok(plan)
}

fn get_plan(conn: &Connection, id: i64) -> CmdResult<Plan> {
    conn.query_row(
        &format!("SELECT {PLAN_COLS} FROM Plan p WHERE p.id = ?1 AND p.deleted_at IS NULL"),
        params![id],
        row_to_plan,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => AppError("找不到这条计划".into()),
        other => other.into(),
    })
}

fn check_priority(priority: i64) -> CmdResult<i64> {
    if (1..=3).contains(&priority) {
        Ok(priority)
    } else {
        Err(AppError("优先级只能是 1（高）、2（中）、3（低）".into()))
    }
}

/// 校验起止日期：都按本地日历日解析，结束不得早于开始。
fn check_range(start: &str, end: &str) -> CmdResult<()> {
    let s = parse_day(start)?;
    let e = parse_day(end)?;
    if e < s {
        return Err(AppError("截止日期不能早于开始日期".into()));
    }
    Ok(())
}

fn non_empty(value: &str, what: &str) -> CmdResult<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(AppError(format!("{what}不能为空")));
    }
    Ok(v.to_string())
}

fn week_start_of(start: &str) -> CmdResult<String> {
    Ok(monday_of(start)?.format("%Y-%m-%d").to_string())
}

/// 计划列表。`filter`: all / today / week / overdue / done / todo / doing。
///
/// 只是 `list_plans_with` 省略方向与标签的简写，目前仅测试在用；
/// 前端要筛选走带 track/tag 的那个命令。
#[cfg(test)]
pub fn list_plans(
    db: &Db,
    filter: Option<&str>,
    priority: Option<i64>,
    from: Option<&str>,
    to: Option<&str>,
    limit: Option<i64>,
) -> CmdResult<Vec<Plan>> {
    list_plans_with(db, filter, priority, from, to, limit, None, None)
}

/// 带方向与标签筛选的版本。
///
/// 标签筛选按「父级含子级」算：选中「保险」时，挂在「保险 / 校责险」下的计划也算命中，
/// 否则父级标签永远筛不出东西，层级就没有意义了。
pub fn list_plans_with(
    db: &Db,
    filter: Option<&str>,
    priority: Option<i64>,
    from: Option<&str>,
    to: Option<&str>,
    limit: Option<i64>,
    track: Option<&str>,
    tag_id: Option<i64>,
) -> CmdResult<Vec<Plan>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut sql = format!("SELECT {PLAN_COLS} FROM Plan p WHERE p.deleted_at IS NULL");
    let mut args: Vec<Value> = Vec::new();
    let now_day = today();
    let monday = monday_of(&now_day)?.format("%Y-%m-%d").to_string();
    let sunday = week_end(monday_of(&now_day)?).format("%Y-%m-%d").to_string();

    match filter.unwrap_or("all") {
        "today" => {
            sql.push_str(
                " AND p.start_date <= ? AND p.end_date >= ? AND p.status NOT IN ('done', 'cancelled')",
            );
            args.push(Value::Text(now_day.clone()));
            args.push(Value::Text(now_day.clone()));
        }
        // 本周要看得见「这周做完了什么」：已完成的留在列表里（排序把它们沉到底部），
        // 只把取消的挡在外面 —— 取消不算本周成果，另有「已取消」筛选口可查。
        "week" => {
            sql.push_str(" AND p.start_date <= ? AND p.end_date >= ? AND p.status <> 'cancelled'");
            args.push(Value::Text(sunday));
            args.push(Value::Text(monday));
        }
        // 延期 = 截止日已过且没结束，与 Plan::is_overdue 同一条口径
        "overdue" => {
            sql.push_str(" AND p.end_date < ? AND p.status NOT IN ('done', 'cancelled')");
            args.push(Value::Text(now_day.clone()));
        }
        "done" => sql.push_str(" AND p.status = 'done'"),
        "cancelled" => sql.push_str(" AND p.status = 'cancelled'"),
        "todo" => sql.push_str(" AND p.status = 'todo'"),
        "doing" => sql.push_str(" AND p.status = 'doing'"),
        _ => {}
    }
    if let Some(t) = track {
        sql.push_str(" AND p.track = ?");
        args.push(Value::Text(check_track(t)?));
    }
    if let Some(tid) = tag_id {
        sql.push_str(
            " AND EXISTS (
                 SELECT 1 FROM PlanTag pt2 JOIN Tag t2 ON t2.id = pt2.tag_id
                 WHERE pt2.plan_id = p.id AND t2.deleted_at IS NULL
                   AND (t2.id = ? OR t2.parent_id = ?)
              )",
        );
        args.push(Value::Integer(tid));
        args.push(Value::Integer(tid));
    }
    if let Some(p) = priority {
        sql.push_str(" AND p.priority = ?");
        args.push(Value::Integer(check_priority(p)?));
    }
    if let Some(f) = from {
        parse_day(f)?;
        sql.push_str(" AND p.end_date >= ?");
        args.push(Value::Text(f.to_string()));
    }
    if let Some(t) = to {
        parse_day(t)?;
        sql.push_str(" AND p.start_date <= ?");
        args.push(Value::Text(t.to_string()));
    }
    // 未完成优先 → 优先级高到低 → 截止日期近到远；同档新录入的在前
    // 未结束优先 → 优先级高到低 → 截止日期近到远；同档新录入的在前。
    // 子任务在列表里紧跟父任务（前端按 parent_id 归组），排序在组内再排一次。
    sql.push_str(
        " ORDER BY (p.status IN ('done', 'cancelled')) ASC, p.priority ASC, p.end_date ASC, p.id DESC",
    );
    if let Some(l) = limit {
        sql.push_str(" LIMIT ?");
        args.push(Value::Integer(l.max(0)));
    }

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), row_to_plan)?;
    let mut plans = rows.collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let ids: Vec<i64> = plans.iter().map(|p| p.id).collect();
    let mut map = tag::tags_of_plans(&conn, &ids)?;
    for p in plans.iter_mut() {
        p.tags = map.remove(&p.id).unwrap_or_default();
    }
    Ok(plans)
}

#[tauri::command]
pub fn plan_list(
    db: State<Db>,
    filter: Option<String>,
    priority: Option<i64>,
    from: Option<String>,
    to: Option<String>,
    limit: Option<i64>,
    track: Option<String>,
    tag_id: Option<i64>,
) -> CmdResult<Vec<Plan>> {
    list_plans_with(
        db.inner(),
        filter.as_deref(),
        priority,
        from.as_deref(),
        to.as_deref(),
        limit,
        track.as_deref(),
        tag_id,
    )
}

fn check_progress(progress: i64) -> CmdResult<i64> {
    if (0..=100).contains(&progress) {
        Ok(progress)
    } else {
        Err(AppError("进度只能是 0 到 100 之间的整数".into()))
    }
}

/// 预计耗时：0 或负数一律当「没填」，存 NULL 比存 0 好判断。
fn check_estimate(minutes: Option<i64>) -> CmdResult<Option<i64>> {
    match minutes {
        None | Some(0) => Ok(None),
        Some(m) if m < 0 => Err(AppError("预计耗时不能是负数".into())),
        Some(m) => Ok(Some(m)),
    }
}

pub fn create_plan(db: &Db, input: PlanCreate) -> CmdResult<Plan> {
    let title = non_empty(&input.title, "计划名称")?;
    let now = now_iso();

    // 先落计划再挂标签：set_plan_tags 内部会自己拿锁，不能和这段共用
    let id = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        // 父任务必须先存在，且父任务本身是顶层 —— 只允许两级，再深就分不清谁是谁了
        let parent = match input.parent_id {
            None | Some(0) => None,
            Some(pid) => {
                let p = get_plan(&conn, pid)?;
                if p.parent_id.is_some() {
                    return Err(AppError("子任务下面不能再挂子任务，最多两级".into()));
                }
                Some(p)
            }
        };
        // 子任务不填日期就沿用父任务的区间；填了按自己的走
        let start = input
            .start_date
            .clone()
            .or_else(|| parent.as_ref().map(|p| p.start_date.clone()))
            .unwrap_or_else(today);
        let end = input
            .end_date
            .clone()
            .or_else(|| parent.as_ref().map(|p| p.end_date.clone()))
            .unwrap_or_else(|| start.clone());
        check_range(&start, &end)?;
        // 子任务默认继承父任务的方向、优先级、目标与项目：拆任务时不该重填一遍
        let priority = check_priority(
            input
                .priority
                .or_else(|| parent.as_ref().map(|p| p.priority))
                .unwrap_or(2),
        )?;
        let track = check_track(
            input
                .track
                .as_deref()
                .or_else(|| parent.as_ref().map(|p| p.track.as_str()))
                .unwrap_or("study"),
        )?;
        let week_start = week_start_of(&start)?;
        let goal_id = goal::check_goal(
            &conn,
            input
                .goal_id
                .or_else(|| parent.as_ref().and_then(|p| p.goal_id)),
        )?;
        let project_id = goal::check_project(
            &conn,
            input
                .project_id
                .or_else(|| parent.as_ref().and_then(|p| p.project_id)),
        )?;
        let estimate = check_estimate(input.estimate_minutes)?;
        let progress = check_progress(input.progress.unwrap_or(0))?;
        let parent_id = parent.as_ref().map(|p| p.id);

        conn.execute(
            "INSERT INTO Plan(title, content, start_date, end_date, status, priority, note,
                              week_start, source, ord, created_at, track, goal_id, project_id,
                              parent_id, progress, estimate_minutes)
             VALUES(?1, ?2, ?3, ?4, 'todo', ?5, ?6, ?7, 'manual', 0, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                title,
                clean_opt(input.content),
                start,
                end,
                priority,
                clean_opt(input.note),
                week_start,
                now,
                track,
                goal_id,
                project_id,
                parent_id,
                progress,
                estimate
            ],
        )?;
        let new_id = conn.last_insert_rowid();
        if parent_id.is_some() {
            rollup_parent(&conn, parent_id)?;
        }
        new_id
    };
    if let Some(tags) = input.tags {
        tag::set_plan_tags(db, id, &tags)?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    get_plan_with_tags(&conn, id)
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

#[tauri::command]
pub fn plan_create(db: State<Db>, input: PlanCreate) -> CmdResult<Plan> {
    create_plan(db.inner(), input)
}

pub fn update_plan(db: &Db, input: PlanUpdate) -> CmdResult<Plan> {
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let current = get_plan(&conn, input.id)?;

        let title = match input.title {
            Some(t) => non_empty(&t, "计划名称")?,
            None => current.title.clone(),
        };
        let start = input.start_date.unwrap_or_else(|| current.start_date.clone());
        let end = input.end_date.unwrap_or_else(|| current.end_date.clone());
        check_range(&start, &end)?;
        let priority = match input.priority {
            Some(p) => check_priority(p)?,
            None => current.priority,
        };
        let track = match input.track {
            Some(t) => check_track(&t)?,
            None => current.track.clone(),
        };
        let content = match input.content {
            Some(c) => clean_opt(Some(c)),
            None => current.content.clone(),
        };
        let note = match input.note {
            Some(n) => clean_opt(Some(n)),
            None => current.note.clone(),
        };
        // 开始日期变了才重算周次，避免无意义写库
        let week_start = if start == current.start_date {
            current.week_start.clone()
        } else {
            week_start_of(&start)?
        };
        // 0 是「摘掉」的信号：前端下拉选「不挂目标」时发 0，库里只存 NULL 或真 id
        let goal_id = match input.goal_id {
            Some(0) => None,
            Some(g) => goal::check_goal(&conn, Some(g))?,
            None => current.goal_id,
        };
        let project_id = match input.project_id {
            Some(0) => None,
            Some(pid) => goal::check_project(&conn, Some(pid))?,
            None => current.project_id,
        };

        let status = match input.status {
            Some(s) => check_status(&s)?,
            None => current.status.clone(),
        };
        let done_at = if status == "done" {
            Some(current.done_at.clone().unwrap_or_else(now_iso))
        } else {
            None
        };
        // 有子任务时进度由子任务算，手改也会被下一次回滚覆盖，所以直接忽略。
        // 「已完成」一律记 100%：状态与进度分开填的话，表格里会出现「已完成 40%」。
        let progress = if status == "done" && current.child_total == 0 {
            100
        } else {
            match input.progress {
                Some(p) if current.child_total == 0 => check_progress(p)?,
                _ => current.progress,
            }
        };
        let estimate = match input.estimate_minutes {
            Some(m) => check_estimate(Some(m))?,
            None => current.estimate_minutes,
        };

        conn.execute(
            "UPDATE Plan SET title = ?1, content = ?2, start_date = ?3, end_date = ?4, priority = ?5,
                             note = ?6, week_start = ?7, updated_at = ?8, track = ?9,
                             goal_id = ?10, project_id = ?11, status = ?12, progress = ?13,
                             estimate_minutes = ?14, done_at = ?15
             WHERE id = ?16",
            params![
                title, content, start, end, priority, note, week_start, now_iso(), track, goal_id,
                project_id, status, progress, estimate, done_at, input.id
            ],
        )?;
        if status != current.status {
            add_event(&conn, input.id, "status", Some(&current.status), Some(&status), None)?;
        }
        if progress != current.progress {
            let (from, to) = (current.progress.to_string(), progress.to_string());
            add_event(&conn, input.id, "progress", Some(&from), Some(&to), None)?;
        }
        // 改了子任务的日期/状态后，父任务的完成度可能变了
        if current.parent_id.is_some() {
            rollup_parent(&conn, current.parent_id)?;
        }
    }
    if let Some(tags) = input.tags {
        tag::set_plan_tags(db, input.id, &tags)?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    get_plan_with_tags(&conn, input.id)
}

#[tauri::command]
pub fn plan_update(db: State<Db>, input: PlanUpdate) -> CmdResult<Plan> {
    update_plan(db.inner(), input)
}

fn check_status(status: &str) -> CmdResult<String> {
    if STATUSES.contains(&status) {
        Ok(status.to_string())
    } else {
        Err(AppError("状态只能是 todo / doing / done / cancelled".into()))
    }
}

/// 记一条变更流水。只有「与原值不同」才写，否则记录会变成噪音。
fn add_event(
    conn: &Connection,
    plan_id: i64,
    kind: &str,
    from: Option<&str>,
    to: Option<&str>,
    reason: Option<&str>,
) -> CmdResult<()> {
    conn.execute(
        "INSERT INTO PlanEvent(plan_id, kind, from_value, to_value, reason, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            plan_id,
            kind,
            from,
            to,
            clean_opt(reason.map(str::to_string)),
            now_iso()
        ],
    )?;
    Ok(())
}

/// 状态切换：任意方向；首次进入 done 写 done_at，离开 done 清空。
/// 完成即 100%，从完成退回则归零；有子任务时下面的 rollup 会用子任务完成度覆盖。
pub fn apply_status(conn: &Connection, id: i64, status: &str) -> CmdResult<Plan> {
    let status = check_status(status)?;
    let current = get_plan(conn, id)?;
    let done_at = if status == "done" {
        Some(current.done_at.clone().unwrap_or_else(now_iso))
    } else {
        None
    };
    let progress = if status == "done" {
        100
    } else if current.status == "done" {
        0
    } else {
        current.progress
    };
    conn.execute(
        "UPDATE Plan SET status = ?1, done_at = ?2, progress = ?3, updated_at = ?4 WHERE id = ?5",
        params![status, done_at, progress, now_iso(), id],
    )?;
    if status != current.status {
        add_event(conn, id, "status", Some(&current.status), Some(&status), None)?;
    }
    if current.parent_id.is_some() {
        rollup_parent(conn, current.parent_id)?;
    }
    get_plan(conn, id)
}

/// 子任务变了之后回滚父任务：进度 = 已完成子任务占比，全部完成就把父任务也标完成。
///
/// 这条规则只在后端算，是因为子任务可能从计划页、目标页、专注台三个入口被改，
/// 前端各写一套必然对不上。父任务被「取消」时不改它的状态，只更新进度 ——
/// 取消是一个明确的决定，不该被一次子任务勾选推翻。
fn rollup_parent(conn: &Connection, parent_id: Option<i64>) -> CmdResult<()> {
    let Some(pid) = parent_id else {
        return Ok(());
    };
    let (total, done): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(status = 'done'), 0) FROM Plan
          WHERE parent_id = ?1 AND deleted_at IS NULL",
        params![pid],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if total == 0 {
        return Ok(());
    }
    let progress = done * 100 / total;
    let current = get_plan(conn, pid)?;

    if current.status == "cancelled" {
        conn.execute(
            "UPDATE Plan SET progress = ?1, updated_at = ?2 WHERE id = ?3",
            params![progress, now_iso(), pid],
        )?;
        return Ok(());
    }

    let (status, done_at) = if done == total {
        if current.status == "done" {
            (current.status.clone(), current.done_at.clone())
        } else {
            ("done".to_string(), Some(now_iso()))
        }
    } else if current.status == "done" {
        // 子任务被撤回：父任务的「已完成」不再成立
        ("doing".to_string(), None)
    } else {
        (current.status.clone(), None)
    };

    conn.execute(
        "UPDATE Plan SET progress = ?1, status = ?2, done_at = ?3, updated_at = ?4 WHERE id = ?5",
        params![progress, status, done_at, now_iso(), pid],
    )?;
    if status != current.status {
        add_event(
            conn,
            pid,
            "status",
            Some(&current.status),
            Some(&status),
            Some("子任务完成度变化"),
        )?;
    }
    Ok(())
}

#[tauri::command]
pub fn plan_set_status(db: State<Db>, id: i64, status: String) -> CmdResult<Plan> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    apply_status(&conn, id, &status)
}

pub fn delete_plan(db: &Db, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let current = get_plan(&conn, id)?;
    let changed = conn.execute(
        "UPDATE Plan SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now_iso(), id],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这条计划".into()));
    }
    // 删掉一条子任务，父任务的完成度会变
    if current.parent_id.is_some() {
        rollup_parent(&conn, current.parent_id)?;
    }
    Ok(())
}

#[tauri::command]
pub fn plan_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    delete_plan(db.inner(), id)
}

/// 顺延（或提前）截止日，并记一条带原因的流水。
///
/// 延期在库里不是状态，而是一次「改截止日」的动作：复盘时要看的是
/// 「推迟了几次、每次为什么」，不是「今天它算不算逾期」。
#[tauri::command]
pub fn plan_postpone(
    db: State<Db>,
    id: i64,
    end_date: String,
    reason: Option<String>,
) -> CmdResult<Plan> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    postpone(&conn, id, &end_date, reason.as_deref())
}

fn postpone(
    conn: &Connection,
    id: i64,
    end_date: &str,
    reason: Option<&str>,
) -> CmdResult<Plan> {
    let current = get_plan(conn, id)?;
    check_range(&current.start_date, end_date)?;
    if current.end_date == end_date {
        return Err(AppError("新的截止日期和原来一样".into()));
    }
    conn.execute(
        "UPDATE Plan SET end_date = ?1, updated_at = ?2 WHERE id = ?3",
        params![end_date, now_iso(), id],
    )?;
    add_event(
        conn,
        id,
        "postpone",
        Some(&current.end_date),
        Some(end_date),
        reason,
    )?;
    get_plan(conn, id)
}

/// 手改进度。有子任务时不允许改，否则一改就被回滚覆盖，人会以为保存失败。
#[tauri::command]
pub fn plan_set_progress(db: State<Db>, id: i64, progress: i64) -> CmdResult<Plan> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    set_progress(&conn, id, progress)
}

fn set_progress(conn: &Connection, id: i64, progress: i64) -> CmdResult<Plan> {
    let current = get_plan(conn, id)?;
    if current.child_total > 0 {
        return Err(AppError(
            "这条任务有子任务，进度按子任务完成度自动算".into(),
        ));
    }
    let progress = check_progress(progress)?;
    if progress == current.progress {
        return Ok(current);
    }
    conn.execute(
        "UPDATE Plan SET progress = ?1, updated_at = ?2 WHERE id = ?3",
        params![progress, now_iso(), id],
    )?;
    let (from, to) = (current.progress.to_string(), progress.to_string());
    add_event(conn, id, "progress", Some(&from), Some(&to), None)?;
    get_plan(conn, id)
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PlanEvent {
    pub id: i64,
    pub plan_id: i64,
    /// postpone / status / progress
    pub kind: String,
    pub from_value: Option<String>,
    pub to_value: Option<String>,
    pub reason: Option<String>,
    pub created_at: String,
}

/// 一条任务的变更流水，新的在前。延期原因就在这里。
#[tauri::command]
pub fn plan_events(db: State<Db>, plan_id: i64) -> CmdResult<Vec<PlanEvent>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, plan_id, kind, from_value, to_value, reason, created_at
           FROM PlanEvent WHERE plan_id = ?1 ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map(params![plan_id], |r| {
        Ok(PlanEvent {
            id: r.get(0)?,
            plan_id: r.get(1)?,
            kind: r.get(2)?,
            from_value: r.get(3)?,
            to_value: r.get(4)?,
            reason: r.get(5)?,
            created_at: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn stats(db: &Db) -> CmdResult<PlanStats> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let now_day = today();
    let monday = monday_of(&now_day)?.format("%Y-%m-%d").to_string();
    let sunday = week_end(monday_of(&now_day)?).format("%Y-%m-%d").to_string();
    let one = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> CmdResult<i64> {
        Ok(conn.query_row(sql, args, |r| r.get(0))?)
    };
    let base = "FROM Plan WHERE deleted_at IS NULL";
    Ok(PlanStats {
        total: one(&format!("SELECT COUNT(*) {base}"), &[])?,
        todo: one(&format!("SELECT COUNT(*) {base} AND status = 'todo'"), &[])?,
        doing: one(&format!("SELECT COUNT(*) {base} AND status = 'doing'"), &[])?,
        done: one(&format!("SELECT COUNT(*) {base} AND status = 'done'"), &[])?,
        cancelled: one(
            &format!("SELECT COUNT(*) {base} AND status = 'cancelled'"),
            &[],
        )?,
        overdue: one(
            &format!(
                "SELECT COUNT(*) {base} AND status NOT IN ('done', 'cancelled') AND end_date < ?1"
            ),
            &[&now_day],
        )?,
        today_pending: one(
            &format!(
                "SELECT COUNT(*) {base} AND status NOT IN ('done', 'cancelled') \
                 AND start_date <= ?1 AND end_date >= ?1"
            ),
            &[&now_day],
        )?,
        week_pending: one(
            &format!(
                "SELECT COUNT(*) {base} AND status NOT IN ('done', 'cancelled') \
                 AND start_date <= ?1 AND end_date >= ?2"
            ),
            &[&sunday, &monday],
        )?,
    })
}

#[tauri::command]
pub fn plan_stats(db: State<Db>) -> CmdResult<PlanStats> {
    stats(db.inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-plan-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn make(db: &Db, title: &str, start: &str, end: Option<&str>, priority: Option<i64>) -> Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                content: None,
                start_date: Some(start.into()),
                end_date: end.map(str::to_string),
                priority,
                note: None,
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn create_fills_defaults_and_derives_week() {
        let (db, dir) = temp_db("defaults");
        let p = make(&db, "读 Rust 所有权", "2026-12-02", None, None);
        assert_eq!(p.start_date, "2026-12-02");
        assert_eq!(p.end_date, "2026-12-02");
        assert_eq!(p.status, "todo");
        assert_eq!(p.priority, 2);
        assert_eq!(p.week_start, "2026-11-30");
        assert_eq!(p.source, "manual");
        assert!(p.done_at.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn create_rejects_bad_input() {
        let (db, dir) = temp_db("reject");
        let empty = create_plan(
            &db,
            PlanCreate {
                title: "   ".into(),
                content: None,
                start_date: None,
                end_date: None,
                priority: None,
                note: None,
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        );
        assert!(empty.unwrap_err().0.contains("计划名称"));

        let reversed = create_plan(
            &db,
            PlanCreate {
                title: "倒挂".into(),
                content: None,
                start_date: Some("2026-12-05".into()),
                end_date: Some("2026-12-01".into()),
                priority: None,
                note: None,
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        );
        assert!(reversed.unwrap_err().0.contains("截止日期"));

        let bad_priority = create_plan(
            &db,
            PlanCreate {
                title: "优先级越界".into(),
                content: None,
                start_date: None,
                end_date: None,
                priority: Some(9),
                note: None,
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        );
        assert!(bad_priority.unwrap_err().0.contains("优先级"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_orders_undone_priority_then_due_date() {
        let (db, dir) = temp_db("order");
        let low = make(&db, "低优先级", "2026-12-01", Some("2026-12-10"), Some(3));
        let high = make(&db, "高优先级", "2026-12-01", Some("2026-12-20"), Some(1));
        let mid_soon = make(&db, "中优先近期", "2026-12-01", Some("2026-12-03"), Some(2));
        let done = make(&db, "已完成", "2026-12-01", Some("2026-12-02"), Some(1));
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, done.id, "done").unwrap();
        }
        let list = list_plans(&db, None, None, None, None, None).unwrap();
        let ids: Vec<i64> = list.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![high.id, mid_soon.id, low.id, done.id]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn filters_today_overdue_week_done() {
        let (db, dir) = temp_db("filters");
        let now = today();
        let sunday = week_end(monday_of(&now).unwrap())
            .format("%Y-%m-%d")
            .to_string();

        let in_today = make(&db, "今天做", &now, None, Some(1));
        let overdue = make(&db, "早该完成", "2020-01-01", Some("2020-01-02"), Some(2));
        let next_week = make(&db, "下周再说", &sunday, Some(&sunday), Some(2));
        let done_today = make(&db, "今天已完成", &now, None, Some(3));
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, done_today.id, "done").unwrap();
        }

        let t = list_plans(&db, Some("today"), None, None, None, None).unwrap();
        let titles: Vec<&str> = t.iter().map(|p| p.title.as_str()).collect();
        assert!(titles.contains(&"今天做"));
        assert!(!titles.contains(&"早该完成"));
        assert!(!titles.contains(&"今天已完成"));

        let o = list_plans(&db, Some("overdue"), None, None, None, None).unwrap();
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].title, "早该完成");

        let w = list_plans(&db, Some("week"), None, None, None, None).unwrap();
        assert!(w.iter().any(|p| p.id == in_today.id));
        // 2020 年的逾期计划与本周无交集
        assert!(!w.iter().any(|p| p.id == overdue.id));
        // 周日单天计划仍在本周内（周一至周日），下周一才出界
        assert!(w.iter().any(|p| p.id == next_week.id));
        // 本周要看得见已经完成的任务（沉在底部，但不该消失）
        assert!(w.iter().any(|p| p.id == done_today.id));
        // 完成的任务排在未完成之后
        let done_at_pos = w.iter().position(|p| p.id == done_today.id).unwrap();
        let todo_at_pos = w.iter().position(|p| p.id == in_today.id).unwrap();
        assert!(done_at_pos > todo_at_pos);

        let d = list_plans(&db, Some("done"), None, None, None, None).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].id, done_today.id);

        let expected_monday = monday_of(&now).unwrap().format("%Y-%m-%d").to_string();
        assert_eq!(in_today.week_start, expected_monday);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn priority_and_range_filters_combine() {
        let (db, dir) = temp_db("combo");
        let a = make(&db, "高·十二月", "2026-12-01", Some("2026-12-05"), Some(1));
        let _b = make(&db, "高·一月", "2027-01-01", Some("2027-01-05"), Some(1));
        let _c = make(&db, "低·十二月", "2026-12-02", Some("2026-12-06"), Some(3));

        let list =
            list_plans(&db, None, Some(1), Some("2026-12-01"), Some("2026-12-31"), None)
                .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, a.id);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn status_switch_writes_and_clears_done_at() {
        let (db, dir) = temp_db("status");
        let p = make(&db, "写周报", "2026-12-02", None, None);
        let conn = db.0.lock().unwrap();
        let doing = apply_status(&conn, p.id, "doing").unwrap();
        assert_eq!(doing.status, "doing");
        assert!(doing.done_at.is_none());

        let done = apply_status(&conn, p.id, "done").unwrap();
        assert_eq!(done.status, "done");
        assert!(done.done_at.is_some());

        let back = apply_status(&conn, p.id, "todo").unwrap();
        assert!(back.done_at.is_none());
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn update_rederives_week_start_only_when_start_moves() {
        let (db, dir) = temp_db("update");
        let p = make(&db, "读《资本论》", "2026-12-01", Some("2026-12-07"), Some(2));

        let same_week = update_plan(
            &db,
            PlanUpdate {
                id: p.id,
                title: Some("读《资本论》第一卷".into()),
                content: Some("第一章".into()),
                start_date: Some("2026-12-03".into()),
                end_date: Some("2026-12-09".into()),
                priority: Some(1),
                note: None,
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(same_week.week_start, "2026-11-30");
        assert_eq!(same_week.priority, 1);
        assert_eq!(same_week.content.as_deref(), Some("第一章"));
        assert_eq!(same_week.status, "todo");

        let moved = update_plan(
            &db,
            PlanUpdate {
                id: p.id,
                title: None,
                content: None,
                start_date: Some("2026-12-08".into()),
                end_date: Some("2026-12-10".into()),
                priority: None,
                note: Some("".into()),
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(moved.week_start, "2026-12-07");
        assert_eq!(moved.title, "读《资本论》第一卷");
        assert!(moved.note.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_is_soft_and_hides_from_list() {
        let (db, dir) = temp_db("delete");
        let p = make(&db, "临时计划", "2026-12-02", None, None);
        delete_plan(&db, p.id).unwrap();
        assert!(list_plans(&db, None, None, None, None, None).unwrap().is_empty());
        assert!(get_plan(&db.0.lock().unwrap(), p.id).is_err());
        let deleted: Option<String> = db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT deleted_at FROM Plan WHERE id = ?1",
                params![p.id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(deleted.is_some());
        // 重复删除给出明确错误
        assert!(delete_plan(&db, p.id).unwrap_err().0.contains("找不到"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stats_counts_pending_and_overdue() {
        let (db, dir) = temp_db("stats");
        let now = today();
        let a = make(&db, "今天", &now, None, Some(1));
        let b = make(&db, "逾期", "2020-01-01", Some("2020-01-02"), Some(2));
        let c = make(&db, "已完成", &now, None, Some(3));
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, c.id, "done").unwrap();
        }
        let s = stats(&db).unwrap();
        assert_eq!(s.total, 3);
        assert_eq!(s.todo, 2);
        assert_eq!(s.done, 1);
        assert_eq!(s.overdue, 1);
        assert_eq!(s.today_pending, 1);
        // 逾期的 2020 年计划与本周无交集
        assert_eq!(s.week_pending, 1);
        assert_ne!(a.id, b.id);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_v5_adds_plan_table() {
        let (db, dir) = temp_db("schema");
        let conn = db.0.lock().unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        // 后续迁移只增表，Plan 的结构由 v5 定下，这里只要求不低于 v5
        assert!(version >= 5);
        // 后续迁移会继续加列，这里只要求 v5 的列都在，且 v10 的 track 已就位
        let cols: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_table_info('Plan')", [], |r| r.get(0))
            .unwrap();
        assert!(cols >= 16, "Plan 列数不应少于 v5 的 16 列，实际 {cols}");
        let has_track: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('Plan') WHERE name = 'track'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has_track, 1, "v10 应给 Plan 加上 track");
        let indexes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'Plan'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(indexes >= 4);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_plan_shows_in_trash_and_can_be_restored() {
        use crate::commands::backup::{list_trash, restore_trash};
        let (db, dir) = temp_db("trash");
        let p = make(&db, "回收站往返", "2026-12-02", None, None);
        delete_plan(&db, p.id).unwrap();

        let trash = list_trash(&db).unwrap();
        let item = trash
            .iter()
            .find(|t| t.entity == "plan" && t.id == p.id)
            .expect("计划应出现在回收站");
        assert_eq!(item.entity_label, "计划");

        restore_trash(&db, "plan", p.id).unwrap();
        let list = list_plans(&db, None, None, None, None, None).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, p.id);
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---- 0.11.0 任务树与执行跟踪 ----

    fn make_child(db: &Db, parent: &Plan, title: &str) -> Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                parent_id: Some(parent.id),
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn subtask_inherits_parent_context() {
        let (db, dir) = temp_db("child-inherit");
        let parent = create_plan(
            &db,
            PlanCreate {
                title: "写校责险方案".into(),
                start_date: Some("2026-12-10".into()),
                end_date: Some("2026-12-20".into()),
                priority: Some(1),
                track: Some("work".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let child = make_child(&db, &parent, "梳理条款");

        // 子任务不填日期就沿用父任务区间，方向与优先级也一起继承
        assert_eq!(child.start_date, "2026-12-10");
        assert_eq!(child.end_date, "2026-12-20");
        assert_eq!(child.track, "work");
        assert_eq!(child.priority, 1);
        assert_eq!(child.parent_id, Some(parent.id));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn subtask_stops_at_two_levels() {
        let (db, dir) = temp_db("child-depth");
        let parent = make(&db, "父任务", "2026-12-02", None, None);
        let child = make_child(&db, &parent, "子任务");
        let err = create_plan(
            &db,
            PlanCreate {
                title: "孙任务".into(),
                parent_id: Some(child.id),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("最多两级"), "实际：{err}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finishing_all_children_completes_parent() {
        let (db, dir) = temp_db("rollup");
        let parent = make(&db, "父任务", "2026-12-02", None, None);
        let a = make_child(&db, &parent, "子 A");
        let b = make_child(&db, &parent, "子 B");

        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, a.id, "done").unwrap();
        }
        let mid = list_plans_with(&db, None, None, None, None, None, None, None).unwrap();
        let p = mid.iter().find(|x| x.id == parent.id).unwrap();
        assert_eq!(p.progress, 50, "两子任务完成一个应为 50%");
        assert_eq!(p.status, "todo", "没全完成前不动父状态");

        // apply_status 需要 &Connection，这里单独拿锁跑第二个
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, b.id, "done").unwrap();
        }
        let done = list_plans_with(&db, None, None, None, None, None, None, None).unwrap();
        let p = done.iter().find(|x| x.id == parent.id).unwrap();
        assert_eq!(p.progress, 100);
        assert_eq!(p.status, "done", "子任务全完成，父任务应自动完成");
        assert!(p.done_at.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reopening_child_reopens_parent() {
        let (db, dir) = temp_db("rollup-back");
        let parent = make(&db, "父任务", "2026-12-02", None, None);
        let a = make_child(&db, &parent, "唯一的子任务");
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, a.id, "done").unwrap();
            apply_status(&conn, a.id, "doing").unwrap();
        }
        let list = list_plans_with(&db, None, None, None, None, None, None, None).unwrap();
        let p = list.iter().find(|x| x.id == parent.id).unwrap();
        assert_eq!(p.status, "doing", "子任务被撤回，父任务不能还算完成");
        assert_eq!(p.progress, 0);
        assert!(p.done_at.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parent_progress_is_not_hand_editable() {
        let (db, dir) = temp_db("rollup-manual");
        let parent = make(&db, "父任务", "2026-12-02", None, None);
        make_child(&db, &parent, "子任务");
        let err = {
            let conn = db.0.lock().unwrap();
            set_progress(&conn, parent.id, 30).unwrap_err()
        };
        assert!(err.to_string().contains("子任务"), "实际：{err}");
        let _ = std::fs::remove_dir_all(dir);
    }


    #[test]
    fn postpone_keeps_reason_and_counts() {
        let (db, dir) = temp_db("postpone");
        let p = make(&db, "整理理赔资料", "2026-12-02", Some("2026-12-05"), None);
        {
            let conn = db.0.lock().unwrap();
            let after = postpone(&conn, p.id, "2026-12-09", Some("客户资料没齐")).unwrap();
            assert_eq!(after.end_date, "2026-12-09");
            assert_eq!(after.postpone_count, 1);

            let events = conn
                .prepare("SELECT kind, from_value, to_value, reason FROM PlanEvent WHERE plan_id = ?1")
                .unwrap()
                .query_map(params![p.id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].0, "postpone");
            assert_eq!(events[0].1.as_deref(), Some("2026-12-05"));
            assert_eq!(events[0].2.as_deref(), Some("2026-12-09"));
            assert_eq!(events[0].3.as_deref(), Some("客户资料没齐"));
        }
        let list = list_plans_with(&db, Some("overdue"), None, None, None, None, None, None).unwrap();
        assert_eq!(list.len(), 0, "顺延到未来后就不再算逾期");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancelled_plan_is_not_overdue() {
        let (db, dir) = temp_db("cancel");
        let p = make(&db, "已经放弃的事", "2026-01-01", Some("2026-01-02"), None);
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, p.id, "cancelled").unwrap();
        }
        let overdue =
            list_plans_with(&db, Some("overdue"), None, None, None, None, None, None).unwrap();
        assert!(overdue.is_empty(), "取消的任务不该一直躺在逾期里");
        let cancelled =
            list_plans_with(&db, Some("cancelled"), None, None, None, None, None, None).unwrap();
        assert_eq!(cancelled.len(), 1);
        let s = stats(&db).unwrap();
        assert_eq!(s.cancelled, 1);
        assert_eq!(s.overdue, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

}
