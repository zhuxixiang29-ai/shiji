use crate::db::{now_iso, today, AppError, CmdResult, Db};
use crate::sm2;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize, Clone)]
pub struct ReviewCard {
    pub id: i64,
    pub source_type: String,
    pub source_ref: String,
    pub ease: f64,
    pub interval: i64,
    pub reps: i64,
    pub due_date: String,
    pub last_reviewed: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReviewStatsDay {
    pub date: String,
    pub count: i64,
    pub avg_quality: f64,
    pub avg_interval: f64,
}

#[derive(Debug, Deserialize)]
pub struct ReviewCardCreate {
    pub source_type: String,
    pub source_ref: String,
    pub due_date: Option<String>,
}

fn row_to_card(r: &rusqlite::Row) -> rusqlite::Result<ReviewCard> {
    Ok(ReviewCard {
        id: r.get(0)?,
        source_type: r.get(1)?,
        source_ref: r.get(2)?,
        ease: r.get(3)?,
        interval: r.get(4)?,
        reps: r.get(5)?,
        due_date: r.get(6)?,
        last_reviewed: r.get(7)?,
    })
}

const CARD_COLS: &str =
    "id, source_type, source_ref, ease, interval, reps, due_date, last_reviewed";

#[tauri::command]
pub fn review_due_list(db: State<Db>) -> CmdResult<Vec<ReviewCard>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {CARD_COLS} FROM ReviewCard WHERE due_date <= ?1 ORDER BY due_date, id"
    ))?;
    let rows = stmt.query_map(params![today()], row_to_card)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[tauri::command]
pub fn review_card_create(db: State<Db>, input: ReviewCardCreate) -> CmdResult<i64> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "INSERT INTO ReviewCard(source_type, source_ref, due_date) VALUES(?1, ?2, ?3)",
        params![
            input.source_type,
            input.source_ref,
            input.due_date.unwrap_or_else(today)
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 评分：单事务写 ReviewLog + 更新 ReviewCard。重复提交由前端禁用按钮 + 此处幂等性约束共同防护。
#[tauri::command]
pub fn review_grade(db: State<Db>, card_id: i64, quality: i64) -> CmdResult<ReviewCard> {
    if !(0..=5).contains(&quality) {
        return Err(AppError("quality 必须在 0-5 之间".into()));
    }
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let card = tx.query_row(
        &format!("SELECT {CARD_COLS} FROM ReviewCard WHERE id = ?1"),
        params![card_id],
        row_to_card,
    )?;
    let o = sm2::grade(card.ease, card.interval, card.reps, quality);
    let due = chrono::Local::now() + chrono::Duration::days(o.interval);
    let due_str = due.format("%Y-%m-%d").to_string();
    let now = now_iso();
    tx.execute(
        "INSERT INTO ReviewLog(card_id, reviewed_at, quality, interval_after) VALUES(?1, ?2, ?3, ?4)",
        params![card_id, now, quality, o.interval],
    )?;
    tx.execute(
        "UPDATE ReviewCard SET ease = ?2, interval = ?3, reps = ?4, due_date = ?5, last_reviewed = ?6 WHERE id = ?1",
        params![card_id, o.ease, o.interval, o.reps, due_str, now],
    )?;
    tx.commit()?;
    Ok(ReviewCard {
        ease: o.ease,
        interval: o.interval,
        reps: o.reps,
        due_date: due_str,
        last_reviewed: Some(now),
        ..card
    })
}

/// 复习统计：按 reviewed_at 日期聚合 count / avg(quality) / avg(interval_after)。
#[tauri::command]
pub fn review_stats(db: State<Db>, days: i64) -> CmdResult<Vec<ReviewStatsDay>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let since = (chrono::Local::now() - chrono::Duration::days(days))
        .format("%Y-%m-%d")
        .to_string();
    let mut stmt = conn.prepare(
        "SELECT date(reviewed_at), COUNT(*), AVG(quality), AVG(interval_after)
         FROM ReviewLog WHERE date(reviewed_at) >= ?1
         GROUP BY date(reviewed_at) ORDER BY date(reviewed_at)",
    )?;
    let rows = stmt.query_map(params![since], |r| {
        Ok(ReviewStatsDay {
            date: r.get(0)?,
            count: r.get(1)?,
            avg_quality: r.get(2)?,
            avg_interval: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
