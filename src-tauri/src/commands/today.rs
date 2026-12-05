use crate::db::{today, AppError, CmdResult, Db};
use chrono::NaiveDate;
use rusqlite::params;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
pub struct TodaySummary {
    pub due_review_count: i64,
    pub planned_minutes: i64,
    pub streak_days: i64,
    pub plan_today_pending: i64,
}

/// 首页概览条：今日到期复习数 / 今日已学时长 / 连续学习天数 / 今日计划待办数。
#[tauri::command]
pub fn today_summary(db: State<Db>) -> CmdResult<TodaySummary> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let today_str = today();
    let due_review_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM ReviewCard
         WHERE due_date <= ?1 AND deleted_at IS NULL AND suspended = 0",
        [&today_str],
        |r| r.get(0),
    )?;
    let planned_minutes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(minutes), 0) FROM StudySession WHERE date = ?1",
        [&today_str],
        |r| r.get(0),
    )?;
    // 连续天数：从今天向前逐日检查 StudySession 或 ReviewLog 是否有记录
    let mut streak = 0i64;
    let mut day = chrono::Local::now().date_naive();
    loop {
        let d = day.format("%Y-%m-%d").to_string();
        let studied: i64 = conn.query_row(
            "SELECT (SELECT COUNT(*) FROM StudySession WHERE date = ?1)
                  + (SELECT COUNT(*) FROM ReviewLog WHERE date(reviewed_at) = ?1)",
            [&d],
            |r| r.get(0),
        )?;
        if studied == 0 {
            // 今天还没有记录时，从昨天起算连续
            if d == today_str {
                day = day.pred_opt().unwrap_or(day);
                continue;
            }
            break;
        }
        streak += 1;
        day = match day.pred_opt() {
            Some(prev) => prev,
            None => break,
        };
        if streak > 3650 {
            break;
        }
    }
    let plan_today_pending: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Plan
         WHERE deleted_at IS NULL AND status NOT IN ('done', 'cancelled')
           AND start_date <= ?1 AND end_date >= ?1",
        [&today_str],
        |r| r.get(0),
    )?;
    Ok(TodaySummary {
        due_review_count,
        planned_minutes,
        streak_days: streak,
        plan_today_pending,
    })
}

/// 今日看板的一行。
///
/// 只列**叶子任务**：有子任务的父任务由子任务代表，否则父子会在同一屏里各算一遍，
/// 「还剩几条」就永远对不上。
#[derive(Debug, Serialize, Clone)]
pub struct TodayItem {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub priority: i64,
    pub start_date: String,
    pub end_date: String,
    pub estimate_minutes: Option<i64>,
    pub progress: i64,
    /// 这条计划累计专注分钟，允许小数（与专注台同一口径）
    pub focus_minutes: f64,
    pub goal_id: Option<i64>,
    pub goal_title: Option<String>,
    pub domain_key: Option<String>,
    pub domain_name: Option<String>,
    /// 逾期天数；0 = 今天到期或还没到期
    pub overdue_days: i64,
}

#[derive(Debug, Serialize, Clone, Default)]
pub struct TodayBoard {
    pub overdue: Vec<TodayItem>,
    pub due_today: Vec<TodayItem>,
    pub doing: Vec<TodayItem>,
    pub planned: Vec<TodayItem>,
    /// 今天要做的预计总时长（含逾期，分钟）
    pub total_minutes: i64,
    /// 今天完成了几条
    pub done_today: i64,
    /// 今天累计专注分钟，允许小数（与专注台、复盘同一口径）
    pub focus_minutes: f64,
    pub overdue_count: i64,
}

/// 把一条计划分到四组里。SQL 的 ORDER BY 与这里用同一套规则，
/// 避免出现「排序按逾期、分组却进了今天」的错位。
fn group_of(end_date: &str, status: &str, today: &str) -> usize {
    if end_date < today {
        0
    } else if end_date == today {
        1
    } else if status == "doing" {
        2
    } else {
        3
    }
}

pub fn board(db: &Db) -> CmdResult<TodayBoard> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let today_str = today();
    let today_date = NaiveDate::parse_from_str(&today_str, "%Y-%m-%d")
        .map_err(|_| AppError("今天这个日期有点问题".into()))?;

    // 排序口径写死在 SQL 里，前端不再排第二遍：
    // 组 → 优先级 → 预计耗时短的先（无估时的排后面） → 截止日 → 新录的在前
    let sql = "SELECT p.id, p.title, p.status, p.priority, p.start_date, p.end_date,
                      p.estimate_minutes, p.progress,
                      (SELECT CAST(ROUND(COALESCE(SUM(r.duration), 0)) AS INTEGER) FROM TimerRecord r
                         WHERE r.plan_id = p.id AND r.mode = 'focus' AND r.deleted_at IS NULL),
                      p.goal_id, g.title, d.key, d.name
               FROM Plan p
               LEFT JOIN Goal g ON g.id = p.goal_id AND g.deleted_at IS NULL
               LEFT JOIN Domain d ON d.id = g.domain_id AND d.deleted_at IS NULL
               WHERE p.deleted_at IS NULL
                 AND p.status NOT IN ('done', 'cancelled')
                 AND p.start_date <= ?1
                 AND NOT EXISTS (SELECT 1 FROM Plan c
                                 WHERE c.parent_id = p.id AND c.deleted_at IS NULL)
               ORDER BY CASE
                          WHEN p.end_date < ?1 THEN 0
                          WHEN p.end_date = ?1 THEN 1
                          WHEN p.status = 'doing' THEN 2
                          ELSE 3
                        END,
                        p.priority ASC,
                        (p.estimate_minutes IS NULL) ASC,
                        p.estimate_minutes ASC,
                        p.end_date ASC,
                        p.id DESC";

    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![today_str], |r| {
        Ok(TodayItem {
            id: r.get(0)?,
            title: r.get(1)?,
            status: r.get(2)?,
            priority: r.get(3)?,
            start_date: r.get(4)?,
            end_date: r.get(5)?,
            estimate_minutes: r.get(6)?,
            progress: r.get(7)?,
            focus_minutes: r.get(8)?,
            goal_id: r.get(9)?,
            goal_title: r.get(10)?,
            domain_key: r.get(11)?,
            domain_name: r.get(12)?,
            overdue_days: 0,
        })
    })?;

    let mut out = TodayBoard::default();
    for row in rows {
        let mut item = row?;
        item.overdue_days = NaiveDate::parse_from_str(&item.end_date, "%Y-%m-%d")
            .map(|d| (today_date - d).num_days().max(0))
            .unwrap_or(0);
        match group_of(&item.end_date, &item.status, &today_str) {
            0 => out.overdue.push(item),
            1 => out.due_today.push(item),
            2 => out.doing.push(item),
            _ => out.planned.push(item),
        }
    }
    out.overdue_count = out.overdue.len() as i64;
    out.total_minutes = out
        .overdue
        .iter()
        .chain(out.due_today.iter())
        .chain(out.doing.iter())
        .chain(out.planned.iter())
        .filter_map(|i| i.estimate_minutes)
        .sum();

    // 完成数与专注时长只认「今天这一天」，与周报口径一致：
    // done_at / start_time 是带时区的 RFC3339，前 10 位就是本地日期
    out.done_today = conn.query_row(
        "SELECT COUNT(*) FROM Plan
         WHERE deleted_at IS NULL AND status = 'done' AND substr(done_at, 1, 10) = ?1",
        params![today_str],
        |r| r.get(0),
    )?;
    out.focus_minutes = conn
        .query_row(
            "SELECT COALESCE(SUM(duration), 0.0) FROM TimerRecord
             WHERE deleted_at IS NULL AND mode = 'focus' AND substr(start_time, 1, 10) = ?1",
            params![today_str],
            |r| r.get::<_, f64>(0),
        )?;

    Ok(out)
}

#[tauri::command]
pub fn today_board(db: State<Db>) -> CmdResult<TodayBoard> {
    board(db.inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{apply_status, create_plan, Plan, PlanCreate};
    use crate::commands::timer::{create_record, TimerCreate};
    use chrono::Duration;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-today-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    /// 相对今天偏移几天，返回 YYYY-MM-DD —— 看板按真实「今天」分组，测试跟着走
    fn day(offset: i64) -> String {
        (chrono::Local::now().date_naive() + Duration::days(offset))
            .format("%Y-%m-%d")
            .to_string()
    }

    fn add(db: &Db, title: &str, start: i64, end: i64, estimate: Option<i64>) -> Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                start_date: Some(day(start)),
                end_date: Some(day(end)),
                estimate_minutes: estimate,
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn board_splits_four_groups_and_skips_parents_and_done() {
        let (db, dir) = temp_db("groups");
        let overdue = add(&db, "早该交的", -5, -2, Some(30));
        let due_today = add(&db, "今天交", -1, 0, Some(45));
        let doing = add(&db, "正在写", 0, 3, Some(20));
        let planned = add(&db, "本周排期", 0, 4, Some(60));
        let done = add(&db, "已经做完", -1, 0, Some(10));
        let future = add(&db, "下周才开始", 2, 3, Some(10));
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, doing.id, "doing").unwrap();
            apply_status(&conn, done.id, "done").unwrap();
        }
        // 父任务不进看板，靠子任务代表
        let parent = add(&db, "父任务", -1, 1, Some(120));
        let child = create_plan(
            &db,
            PlanCreate {
                title: "子任务".into(),
                parent_id: Some(parent.id),
                start_date: Some(day(0)),
                end_date: Some(day(0)),
                ..Default::default()
            },
        )
        .unwrap();

        let b = board(&db).unwrap();
        assert_eq!(b.overdue.len(), 1);
        assert_eq!(b.overdue[0].id, overdue.id);
        assert_eq!(b.overdue[0].overdue_days, 2);

        let due_ids: Vec<i64> = b.due_today.iter().map(|i| i.id).collect();
        assert!(due_ids.contains(&due_today.id));
        assert!(due_ids.contains(&child.id));
        assert!(!due_ids.contains(&parent.id), "父任务不该和子任务一起出现");

        assert_eq!(b.doing.len(), 1);
        assert_eq!(b.doing[0].id, doing.id);
        assert_eq!(b.planned.len(), 1);
        assert_eq!(b.planned[0].id, planned.id);
        assert!(!b.planned.iter().any(|i| i.id == future.id));
        assert!(!b.overdue.iter().any(|i| i.id == done.id));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn board_orders_by_priority_then_short_estimate() {
        let (db, dir) = temp_db("order");
        let low = add(&db, "低", 0, 0, Some(10));
        let high_long = create_plan(
            &db,
            PlanCreate {
                title: "高·长".into(),
                start_date: Some(day(0)),
                end_date: Some(day(0)),
                priority: Some(1),
                estimate_minutes: Some(90),
                ..Default::default()
            },
        )
        .unwrap();
        let high_short = create_plan(
            &db,
            PlanCreate {
                title: "高·短".into(),
                start_date: Some(day(0)),
                end_date: Some(day(0)),
                priority: Some(1),
                estimate_minutes: Some(20),
                ..Default::default()
            },
        )
        .unwrap();
        let high_short2 = create_plan(
            &db,
            PlanCreate {
                title: "高·更短".into(),
                start_date: Some(day(0)),
                end_date: Some(day(0)),
                priority: Some(1),
                estimate_minutes: Some(5),
                ..Default::default()
            },
        )
        .unwrap();

        let ids: Vec<i64> = board(&db)
            .unwrap()
            .due_today
            .iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(
            ids,
            vec![high_short2.id, high_short.id, high_long.id, low.id],
            "先按优先级，再让短的先上"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn board_stats_only_count_today() {
        let (db, dir) = temp_db("stats");
        add(&db, "今天一", 0, 0, Some(30));
        add(&db, "今天二", 0, 0, Some(45));
        add(&db, "旧账", -3, -1, Some(60));
        let finished = add(&db, "今天做完", 0, 0, Some(15));
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, finished.id, "done").unwrap();
        }
        // 今天的专注 25 分钟 + 昨天的 10 分钟（不该算进来）
        {
            let mk = |start: String, minutes: f64, plan_id: Option<i64>| TimerCreate {
                start_time: format!("{start}T09:00:00+08:00"),
                end_time: format!("{start}T09:25:00+08:00"),
                duration: minutes,
                mode: "focus".into(),
                plan_id,
                note: None,
            };
            create_record(&db, mk(day(0), 25.0, Some(finished.id))).unwrap();
            create_record(&db, mk(day(-1), 10.0, None)).unwrap();
        }

        let b = board(&db).unwrap();
        // 今天两条未完成 30+45，加逾期那条 60（逾期也要计入今天要花的时间）
        assert_eq!(b.total_minutes, 135);
        assert_eq!(b.overdue_count, 1);
        assert_eq!(b.done_today, 1);
        assert_eq!(b.focus_minutes, 25.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn board_is_empty_on_a_clean_day() {
        let (db, dir) = temp_db("empty");
        let b = board(&db).unwrap();
        assert!(b.overdue.is_empty() && b.due_today.is_empty() && b.doing.is_empty());
        assert!(b.planned.is_empty());
        assert_eq!(b.total_minutes, 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}

