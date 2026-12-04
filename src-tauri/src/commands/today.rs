use crate::db::{today, AppError, CmdResult, Db};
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
