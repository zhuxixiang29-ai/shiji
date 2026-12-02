//! 复习中心：建卡、编辑、暂停、删除、队列、评分、撤销。
//!
//! 状态可重放：撤销一次评分 = 删除最后一条 ReviewLog，再把余下日志按 SM-2 重放，
//! 因此不需要额外存「上一状态」列，也不会出现卡片与日志对不上。

use crate::db::{now_iso, today, AppError, CmdResult, Db};
use crate::sm2;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize, Clone)]
pub struct ReviewCard {
    pub id: i64,
    pub source_type: String,
    pub source_ref: String,
    pub front: Option<String>,
    pub back: Option<String>,
    pub ease: f64,
    pub interval: i64,
    pub reps: i64,
    pub due_date: String,
    pub last_reviewed: Option<String>,
    pub suspended: bool,
    pub tags: Vec<String>,
    pub leech_count: i64,
    pub created_at: Option<String>,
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
    pub source_type: Option<String>,
    pub source_ref: Option<String>,
    pub front: Option<String>,
    pub back: Option<String>,
    pub tags: Option<Vec<String>>,
    pub due_date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReviewCardUpdate {
    pub id: i64,
    pub front: Option<String>,
    pub back: Option<String>,
    pub tags: Option<Vec<String>>,
    pub due_date: Option<String>,
}

// 四档评分的取值：忘记 0 / 困难 2 / 良好 4 / 简单 5（与 SM-2 的 quality 一一对应）

fn row_to_card(r: &rusqlite::Row) -> rusqlite::Result<ReviewCard> {
    let tags_raw: String = r.get(9)?;
    Ok(ReviewCard {
        id: r.get(0)?,
        source_type: r.get(1)?,
        source_ref: r.get(2)?,
        front: r.get(3)?,
        back: r.get(4)?,
        ease: r.get(5)?,
        interval: r.get(6)?,
        reps: r.get(7)?,
        due_date: r.get(8)?,
        tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
        suspended: r.get::<_, i64>(10)? != 0,
        leech_count: r.get(11)?,
        last_reviewed: r.get(12)?,
        created_at: r.get(13)?,
    })
}

const CARD_COLS: &str = "id, source_type, source_ref, front, back, ease, interval, reps,
     due_date, tags, suspended, leech_count, last_reviewed, created_at";

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim().to_string();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn get_card(conn: &Connection, id: i64) -> CmdResult<ReviewCard> {
    conn.query_row(
        &format!("SELECT {CARD_COLS} FROM ReviewCard WHERE id = ?1"),
        params![id],
        row_to_card,
    )
    .map_err(|_| AppError("找不到这张卡片".into()))
}

fn list_cards(conn: &Connection, filter: &str) -> CmdResult<Vec<ReviewCard>> {
    let sql = match filter {
        "due" => format!(
            "SELECT {CARD_COLS} FROM ReviewCard
             WHERE deleted_at IS NULL AND suspended = 0 AND due_date <= ?1
             ORDER BY due_date, id"
        ),
        "suspended" => format!(
            "SELECT {CARD_COLS} FROM ReviewCard
             WHERE deleted_at IS NULL AND suspended = 1 ORDER BY due_date, id"
        ),
        "new" => format!(
            "SELECT {CARD_COLS} FROM ReviewCard
             WHERE deleted_at IS NULL AND reps = 0 ORDER BY created_at, id"
        ),
        _ => format!(
            "SELECT {CARD_COLS} FROM ReviewCard
             WHERE deleted_at IS NULL ORDER BY due_date, id"
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = match filter {
        "due" => stmt.query_map(params![today()], row_to_card)?,
        _ => stmt.query_map([], row_to_card)?,
    };
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 队列排序：逾期 → 今日到期 → 新卡；单次最多 20 张。
fn build_queue(conn: &Connection, limit: i64) -> CmdResult<Vec<ReviewCard>> {
    let sql = format!(
        "SELECT {CARD_COLS} FROM ReviewCard
         WHERE deleted_at IS NULL AND suspended = 0 AND due_date <= ?1
         ORDER BY CASE WHEN due_date < ?1 THEN 0 WHEN reps = 0 THEN 2 ELSE 1 END,
                  due_date, id
         LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![today(), limit.clamp(1, 200)], row_to_card)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[tauri::command]
pub fn review_card_list(db: State<Db>, filter: Option<String>) -> CmdResult<Vec<ReviewCard>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    list_cards(&conn, filter.as_deref().unwrap_or("all"))
}

#[tauri::command]
pub fn review_queue(db: State<Db>, limit: Option<i64>) -> CmdResult<Vec<ReviewCard>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    build_queue(&conn, limit.unwrap_or(20))
}

#[tauri::command]
pub fn review_due_list(db: State<Db>) -> CmdResult<Vec<ReviewCard>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    list_cards(&conn, "due")
}

pub fn create_card(db: &Db, input: ReviewCardCreate) -> CmdResult<ReviewCard> {
    let front = input.front.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let back = input.back.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let source_type = input.source_type.unwrap_or_else(|| "manual".into());
    let source_ref = input
        .source_ref
        .or_else(|| front.clone())
        .ok_or_else(|| AppError("卡片正面不能为空".into()))?;
    let tags = normalize_tags(input.tags.unwrap_or_default());
    let tags_json = serde_json::to_string(&tags).map_err(|e| AppError(e.to_string()))?;
    let now = now_iso();
    let id = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "INSERT INTO ReviewCard(source_type, source_ref, front, back, due_date, tags, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                source_type,
                source_ref,
                front,
                back,
                input.due_date.unwrap_or_else(today),
                tags_json,
                now
            ],
        )?;
        conn.last_insert_rowid()
    };
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    get_card(&conn, id)
}

#[tauri::command]
pub fn review_card_create(db: State<Db>, input: ReviewCardCreate) -> CmdResult<ReviewCard> {
    create_card(db.inner(), input)
}

#[tauri::command]
pub fn review_card_update(db: State<Db>, input: ReviewCardUpdate) -> CmdResult<ReviewCard> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    if let Some(front) = input.front {
        conn.execute(
            "UPDATE ReviewCard SET front = ?2 WHERE id = ?1",
            params![input.id, front.trim()],
        )?;
    }
    if let Some(back) = input.back {
        conn.execute(
            "UPDATE ReviewCard SET back = ?2 WHERE id = ?1",
            params![input.id, back.trim()],
        )?;
    }
    if let Some(due) = input.due_date {
        conn.execute(
            "UPDATE ReviewCard SET due_date = ?2 WHERE id = ?1",
            params![input.id, due],
        )?;
    }
    if let Some(tags) = input.tags {
        let json = serde_json::to_string(&normalize_tags(tags)).map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "UPDATE ReviewCard SET tags = ?2 WHERE id = ?1",
            params![input.id, json],
        )?;
    }
    get_card(&conn, input.id)
}

#[tauri::command]
pub fn review_card_suspend(db: State<Db>, id: i64, suspended: bool) -> CmdResult<ReviewCard> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "UPDATE ReviewCard SET suspended = ?2 WHERE id = ?1",
        params![id, if suspended { 1 } else { 0 }],
    )?;
    get_card(&conn, id)
}

/// 软删除：进回收站，可在设置页恢复。
#[tauri::command]
pub fn review_card_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE ReviewCard SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_iso()],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这张卡片".into()));
    }
    Ok(())
}

/// 评分：单事务写 ReviewLog + 更新 ReviewCard；连续按错由前端禁用按钮兜底。
pub fn grade_card(db: &Db, card_id: i64, quality: i64) -> CmdResult<ReviewCard> {
    if !(0..=5).contains(&quality) {
        return Err(AppError("quality 必须在 0-5 之间".into()));
    }
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let card = get_card(&tx, card_id)?;
    let o = sm2::grade(card.ease, card.interval, card.reps, quality);
    let due = chrono::Local::now() + chrono::Duration::days(o.interval);
    let due_str = due.format("%Y-%m-%d").to_string();
    let now = now_iso();
    let leech = if quality < 3 { card.leech_count + 1 } else { card.leech_count };
    tx.execute(
        "INSERT INTO ReviewLog(card_id, reviewed_at, quality, interval_after) VALUES(?1, ?2, ?3, ?4)",
        params![card_id, now, quality, o.interval],
    )?;
    tx.execute(
        "UPDATE ReviewCard SET ease = ?2, interval = ?3, reps = ?4, due_date = ?5,
                last_reviewed = ?6, leech_count = ?7 WHERE id = ?1",
        params![card_id, o.ease, o.interval, o.reps, due_str, now, leech],
    )?;
    tx.commit()?;
    get_card(&conn, card_id)
}

#[tauri::command]
pub fn review_grade(db: State<Db>, card_id: i64, quality: i64) -> CmdResult<ReviewCard> {
    grade_card(db.inner(), card_id, quality)
}

/// 撤销最近一次评分：删掉最后一条日志，按余下日志重放卡片状态。
pub fn undo_grade(db: &Db, card_id: i64) -> CmdResult<ReviewCard> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let last_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM ReviewLog WHERE card_id = ?1 ORDER BY id DESC LIMIT 1",
            params![card_id],
            |r| r.get(0),
        )
        .ok();
    let log_id = last_id.ok_or_else(|| AppError("这张卡片还没有评分记录".into()))?;
    tx.execute("DELETE FROM ReviewLog WHERE id = ?1", params![log_id])?;
    replay_card(&tx, card_id)?;
    tx.commit()?;
    get_card(&conn, card_id)
}

#[tauri::command]
pub fn review_undo(db: State<Db>, card_id: i64) -> CmdResult<ReviewCard> {
    undo_grade(db.inner(), card_id)
}

/// 从空状态按历史日志重放，得到当前 ease / interval / reps / due_date / leech。
fn replay_card(conn: &Connection, card_id: i64) -> CmdResult<()> {
    let mut stmt = conn.prepare(
        "SELECT reviewed_at, quality FROM ReviewLog WHERE card_id = ?1 ORDER BY id",
    )?;
    let logs = stmt
        .query_map(params![card_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let (mut ease, mut interval, mut reps) = (2.5_f64, 0_i64, 0_i64);
    let mut leech = 0_i64;
    let mut last_at: Option<String> = None;
    let mut due = today();
    for (at, quality) in &logs {
        let o = sm2::grade(ease, interval, reps, *quality);
        ease = o.ease;
        interval = o.interval;
        reps = o.reps;
        if *quality < 3 {
            leech += 1;
        }
        last_at = Some(at.clone());
        due = due_after(at, o.interval);
    }
    conn.execute(
        "UPDATE ReviewCard SET ease = ?2, interval = ?3, reps = ?4, due_date = ?5,
                last_reviewed = ?6, leech_count = ?7 WHERE id = ?1",
        params![card_id, ease, interval, reps, due, last_at, leech],
    )?;
    Ok(())
}

fn due_after(reviewed_at: &str, interval: i64) -> String {
    chrono::DateTime::parse_from_rfc3339(reviewed_at)
        .map(|d| (d + chrono::Duration::days(interval)).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| today())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-review-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn manual_card(db: &Db, front: &str) -> ReviewCard {
        create_card(
            db,
            ReviewCardCreate {
                source_type: Some("manual".into()),
                source_ref: None,
                front: Some(front.into()),
                back: Some("背面".into()),
                tags: Some(vec!["学习".into()]),
                due_date: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn manual_card_enters_queue_and_can_be_graded() {
        let (db, dir) = temp_db("queue");
        let card = manual_card(&db, "什么是 SM-2");
        assert_eq!(card.source_ref, "什么是 SM-2", "正面兜底做 source_ref");
        let queue = {
            let conn = db.0.lock().unwrap();
            build_queue(&conn, 20).unwrap()
        };
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].id, card.id);

        let graded = grade_card(&db, card.id, 4).unwrap();
        assert_eq!(graded.reps, 1);
        assert!(graded.due_date > today(), "良好应推到明天以后");
        let again = {
            let conn = db.0.lock().unwrap();
            build_queue(&conn, 20).unwrap()
        };
        assert!(again.is_empty(), "评过分的卡不再进今日队列");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn suspended_card_leaves_queue_and_comes_back() {
        let (db, dir) = temp_db("suspend");
        let card = manual_card(&db, "暂停测试");
        set_suspended(&db, card.id, true);
        assert!(queue_is_empty(&db), "暂停后不进队列");
        set_suspended(&db, card.id, false);
        assert!(!queue_is_empty(&db), "恢复后按 due_date 回来");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn set_suspended(db: &Db, id: i64, on: bool) {
        let conn = db.0.lock().unwrap();
        conn.execute(
            "UPDATE ReviewCard SET suspended = ?2 WHERE id = ?1",
            params![id, if on { 1 } else { 0 }],
        )
        .unwrap();
    }

    fn queue_is_empty(db: &Db) -> bool {
        let conn = db.0.lock().unwrap();
        build_queue(&conn, 20).unwrap().is_empty()
    }

    #[test]
    fn undo_replays_earlier_logs_and_restores_state() {
        let (db, dir) = temp_db("undo");
        let card = manual_card(&db, "撤销测试");
        grade_card(&db, card.id, 4).unwrap();
        let after = grade_card(&db, card.id, 5).unwrap();
        assert_eq!(after.reps, 2);

        let undone = undo_grade(&db, card.id).unwrap();
        assert_eq!(undone.reps, 1, "只撤最后一次");
        let undone2 = undo_grade(&db, card.id).unwrap();
        assert_eq!(undone2.reps, 0);
        assert_eq!(undone2.ease, card.ease);
        assert_eq!(undone2.interval, card.interval);
        assert!(undo_grade(&db, card.id).is_err(), "没有日志时应报错");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn soft_deleted_card_disappears_from_lists() {
        let (db, dir) = temp_db("delete");
        let card = manual_card(&db, "删除测试");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE ReviewCard SET deleted_at = ?2 WHERE id = ?1",
                params![card.id, now_iso()],
            )
            .unwrap();
        }
        let conn = db.0.lock().unwrap();
        assert!(list_cards(&conn, "all").unwrap().is_empty());
        assert!(list_cards(&conn, "new").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn leech_count_tracks_failures() {
        let (db, dir) = temp_db("leech");
        let card = manual_card(&db, "难卡");
        grade_card(&db, card.id, 0).unwrap();
        let after = grade_card(&db, card.id, 0).unwrap();
        assert_eq!(after.leech_count, 2);
        let _ = std::fs::remove_dir_all(dir);
    }
}
