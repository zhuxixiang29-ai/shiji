use crate::db::{AppError, CmdResult, Db};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Deserialize)]
pub struct SessionCreate {
    pub date: String,
    pub minutes: i64,
    pub path_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct StudyStatsDay {
    pub date: String,
    pub minutes: i64,
}

#[tauri::command]
pub fn session_add(db: State<Db>, input: SessionCreate) -> CmdResult<i64> {
    if input.minutes <= 0 {
        return Err(AppError("学习时长必须为正数".into()));
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "INSERT INTO StudySession(date, minutes, path_id) VALUES(?1, ?2, ?3)",
        params![input.date, input.minutes, input.path_id],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 学习时长统计：按 date 聚合 sum(minutes)。
#[tauri::command]
pub fn session_stats(db: State<Db>, days: i64) -> CmdResult<Vec<StudyStatsDay>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let since = (chrono::Local::now() - chrono::Duration::days(days))
        .format("%Y-%m-%d")
        .to_string();
    let mut stmt = conn.prepare(
        "SELECT date, SUM(minutes) FROM StudySession WHERE date >= ?1
         GROUP BY date ORDER BY date",
    )?;
    let rows = stmt.query_map(params![since], |r| {
        Ok(StudyStatsDay {
            date: r.get(0)?,
            minutes: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
