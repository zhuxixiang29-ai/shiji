//! 学习计划中心（0.3.0 P1）：单一 Plan 表，手动增删改查 + 今日计划。
//! 周次在写入时由 start_date 推导并落库，查询不再临时计算。

use super::goal;
use super::tag::{self, Tag};
use crate::dates::{monday_of, parse_day, week_end};
use crate::db::{now_iso, today, AppError, CmdResult, Db};
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

pub const PLAN_COLS: &str = "id, title, content, start_date, end_date, status, priority, note, \
                             week_start, source, source_batch, done_at, ord, created_at, updated_at, \
                             track, goal_id, project_id";

/// 三方向：学习 / 工作 / 生活。配色在前端令牌里，这里只管合法值。
pub const TRACKS: &[&str] = &["study", "work", "life"];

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
    /// 挂着的标签，按「父在前、子紧随」排好
    pub tags: Vec<Tag>,
}

#[derive(Debug, Deserialize)]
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
}

#[derive(Debug, Deserialize)]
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
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct PlanStats {
    pub total: i64,
    pub todo: i64,
    pub doing: i64,
    pub done: i64,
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
        &format!("SELECT {PLAN_COLS} FROM Plan WHERE id = ?1 AND deleted_at IS NULL"),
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
    let mut sql = format!("SELECT {PLAN_COLS} FROM Plan WHERE deleted_at IS NULL");
    let mut args: Vec<Value> = Vec::new();
    let now_day = today();
    let monday = monday_of(&now_day)?.format("%Y-%m-%d").to_string();
    let sunday = week_end(monday_of(&now_day)?).format("%Y-%m-%d").to_string();

    match filter.unwrap_or("all") {
        "today" => {
            sql.push_str(" AND start_date <= ? AND end_date >= ? AND status <> 'done'");
            args.push(Value::Text(now_day.clone()));
            args.push(Value::Text(now_day.clone()));
        }
        "week" => {
            sql.push_str(" AND start_date <= ? AND end_date >= ? AND status <> 'done'");
            args.push(Value::Text(sunday));
            args.push(Value::Text(monday));
        }
        "overdue" => {
            sql.push_str(" AND end_date < ? AND status <> 'done'");
            args.push(Value::Text(now_day.clone()));
        }
        "done" => sql.push_str(" AND status = 'done'"),
        "todo" => sql.push_str(" AND status = 'todo'"),
        "doing" => sql.push_str(" AND status = 'doing'"),
        _ => {}
    }
    if let Some(t) = track {
        sql.push_str(" AND track = ?");
        args.push(Value::Text(check_track(t)?));
    }
    if let Some(tid) = tag_id {
        sql.push_str(
            " AND EXISTS (
                 SELECT 1 FROM PlanTag pt2 JOIN Tag t2 ON t2.id = pt2.tag_id
                 WHERE pt2.plan_id = Plan.id AND t2.deleted_at IS NULL
                   AND (t2.id = ? OR t2.parent_id = ?)
              )",
        );
        args.push(Value::Integer(tid));
        args.push(Value::Integer(tid));
    }
    if let Some(p) = priority {
        sql.push_str(" AND priority = ?");
        args.push(Value::Integer(check_priority(p)?));
    }
    if let Some(f) = from {
        parse_day(f)?;
        sql.push_str(" AND end_date >= ?");
        args.push(Value::Text(f.to_string()));
    }
    if let Some(t) = to {
        parse_day(t)?;
        sql.push_str(" AND start_date <= ?");
        args.push(Value::Text(t.to_string()));
    }
    // 未完成优先 → 优先级高到低 → 截止日期近到远；同档新录入的在前
    sql.push_str(" ORDER BY (status = 'done') ASC, priority ASC, end_date ASC, id DESC");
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

pub fn create_plan(db: &Db, input: PlanCreate) -> CmdResult<Plan> {
    let title = non_empty(&input.title, "计划名称")?;
    let start = input.start_date.unwrap_or_else(today);
    let end = input.end_date.unwrap_or_else(|| start.clone());
    check_range(&start, &end)?;
    let priority = check_priority(input.priority.unwrap_or(2))?;
    let track = check_track(input.track.as_deref().unwrap_or("study"))?;
    let week_start = week_start_of(&start)?;
    let now = now_iso();

    // 先落计划再挂标签：set_plan_tags 内部会自己拿锁，不能和这段共用
    let id = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        // 关联目标/项目先校验存在性：挂到已删的 id 上，列表里点进去是空的
        let goal_id = goal::check_goal(&conn, input.goal_id)?;
        let project_id = goal::check_project(&conn, input.project_id)?;
        conn.execute(
            "INSERT INTO Plan(title, content, start_date, end_date, status, priority, note,
                              week_start, source, ord, created_at, track, goal_id, project_id)
             VALUES(?1, ?2, ?3, ?4, 'todo', ?5, ?6, ?7, 'manual', 0, ?8, ?9, ?10, ?11)",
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
                project_id
            ],
        )?;
        conn.last_insert_rowid()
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

        conn.execute(
            "UPDATE Plan SET title = ?1, content = ?2, start_date = ?3, end_date = ?4, priority = ?5,
                             note = ?6, week_start = ?7, updated_at = ?8, track = ?9,
                             goal_id = ?10, project_id = ?11
             WHERE id = ?12",
            params![
                title, content, start, end, priority, note, week_start, now_iso(), track, goal_id,
                project_id, input.id
            ],
        )?;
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

/// 状态切换：任意方向；首次进入 done 写 done_at，离开 done 清空。
pub fn apply_status(conn: &Connection, id: i64, status: &str) -> CmdResult<Plan> {
    if !matches!(status, "todo" | "doing" | "done") {
        return Err(AppError("状态只能是 todo / doing / done".into()));
    }
    let current = get_plan(conn, id)?;
    let done_at = if status == "done" {
        Some(current.done_at.clone().unwrap_or_else(now_iso))
    } else {
        None
    };
    conn.execute(
        "UPDATE Plan SET status = ?1, done_at = ?2, updated_at = ?3 WHERE id = ?4",
        params![status, done_at, now_iso(), id],
    )?;
    get_plan(conn, id)
}

#[tauri::command]
pub fn plan_set_status(db: State<Db>, id: i64, status: String) -> CmdResult<Plan> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    apply_status(&conn, id, &status)
}

pub fn delete_plan(db: &Db, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE Plan SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now_iso(), id],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这条计划".into()));
    }
    Ok(())
}

#[tauri::command]
pub fn plan_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    delete_plan(db.inner(), id)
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
        overdue: one(
            &format!("SELECT COUNT(*) {base} AND status <> 'done' AND end_date < ?1"),
            &[&now_day],
        )?,
        today_pending: one(
            &format!(
                "SELECT COUNT(*) {base} AND status <> 'done' AND start_date <= ?1 AND end_date >= ?1"
            ),
            &[&now_day],
        )?,
        week_pending: one(
            &format!(
                "SELECT COUNT(*) {base} AND status <> 'done' AND start_date <= ?1 AND end_date >= ?2"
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
}
