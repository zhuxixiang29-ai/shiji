//! 日记：按日期唯一归档，纯文本正文保留换行，标签以 JSON 数组存储。
//! 自动保存由前端防抖调用 diary_save，后端只做 UPSERT。

use crate::db::{now_iso, AppError, CmdResult, Db};
use chrono::NaiveDate;
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
pub struct Diary {
    pub id: i64,
    pub date: String,
    pub content: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn valid_date(date: &str) -> CmdResult<()> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| AppError("日期格式应为 YYYY-MM-DD".into()))
}

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let t = tag.trim().to_string();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn row_to_diary(r: &rusqlite::Row<'_>) -> rusqlite::Result<Diary> {
    let tags_raw: String = r.get(3)?;
    let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
    Ok(Diary {
        id: r.get(0)?,
        date: r.get(1)?,
        content: r.get(2)?,
        tags,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn query_by_date(conn: &Connection, date: &str) -> CmdResult<Option<Diary>> {
    let mut stmt = conn.prepare(
        "SELECT id, date, content, tags, created_at, updated_at FROM Diary WHERE date = ?1",
    )?;
    let mut rows = stmt.query(params![date])?;
    match rows.next()? {
        Some(r) => Ok(Some(row_to_diary(r)?)),
        None => Ok(None),
    }
}

pub fn get_diary(db: &Db, date: &str) -> CmdResult<Option<Diary>> {
    valid_date(date)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    query_by_date(&conn, date)
}

pub fn save_diary(db: &Db, date: &str, content: &str, tags: Vec<String>) -> CmdResult<Diary> {
    valid_date(date)?;
    let tags = normalize_tags(tags);
    let tags_json = serde_json::to_string(&tags)
        .map_err(|e| AppError(format!("标签序列化失败: {e}")))?;
    let now = now_iso();
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "INSERT INTO Diary(date, content, tags, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(date) DO UPDATE SET
               content = excluded.content,
               tags = excluded.tags,
               updated_at = excluded.updated_at",
            params![date, content, tags_json, now],
        )?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    query_by_date(&conn, date)?.ok_or_else(|| AppError("日记保存后未能读回".into()))
}

pub fn list_diaries(
    db: &Db,
    start_date: Option<String>,
    end_date: Option<String>,
    tag: Option<String>,
    keyword: Option<String>,
) -> CmdResult<Vec<Diary>> {
    let mut sql = String::from(
        "SELECT id, date, content, tags, created_at, updated_at FROM Diary WHERE 1 = 1",
    );
    let mut values: Vec<Value> = Vec::new();

    if let Some(s) = start_date {
        valid_date(&s)?;
        sql.push_str(" AND date >= ?");
        values.push(Value::Text(s));
    }
    if let Some(e) = end_date {
        valid_date(&e)?;
        sql.push_str(" AND date <= ?");
        values.push(Value::Text(e));
    }
    if let Some(k) = keyword {
        if !k.trim().is_empty() {
            sql.push_str(" AND content LIKE ?");
            values.push(Value::Text(format!("%{}%", k.trim())));
        }
    }
    sql.push_str(" ORDER BY date DESC, id DESC");

    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(&sql)?;
    let mut rows: Vec<Diary> = stmt
        .query_map(params_from_iter(values), row_to_diary)?
        .collect::<Result<_, _>>()?;

    if let Some(t) = tag {
        let t = t.trim();
        if !t.is_empty() {
            rows.retain(|d| d.tags.iter().any(|x| x == t));
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn diary_get(db: State<Db>, date: String) -> CmdResult<Option<Diary>> {
    get_diary(db.inner(), &date)
}

#[tauri::command]
pub fn diary_save(db: State<Db>, date: String, content: String, tags: Vec<String>) -> CmdResult<Diary> {
    save_diary(db.inner(), &date, &content, tags)
}

#[tauri::command]
pub fn diary_list(
    db: State<Db>,
    start_date: Option<String>,
    end_date: Option<String>,
    tag: Option<String>,
    keyword: Option<String>,
) -> CmdResult<Vec<Diary>> {
    list_diaries(db.inner(), start_date, end_date, tag, keyword)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use rusqlite::params;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-diary-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    #[test]
    fn diary_upsert_keeps_one_row_per_date() {
        let (db, dir) = temp_db("upsert");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO Diary(date, content, tags, created_at, updated_at)
                 VALUES('2026-12-02', '第一行', '[\"学习\"]', '2026-12-02T08:00:00', '2026-12-02T08:00:00')",
                params![],
            )
            .unwrap();
        }
        let saved = save_diary(
            &db,
            "2026-12-02",
            "第一行\n第二行",
            vec!["学习".into(), "工作".into()],
        )
        .unwrap();
        assert_eq!(saved.content, "第一行\n第二行");
        assert_eq!(saved.tags, vec!["学习", "工作"]);
        assert_eq!(saved.created_at, "2026-12-02T08:00:00");
        let conn = db.0.lock().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM Diary WHERE date = '2026-12-02'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn diary_list_filters_by_date_tag_and_keyword() {
        let (db, dir) = temp_db("list");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO Diary(date, content, tags, created_at, updated_at) VALUES
                 ('2026-12-01', '学了 Rust', '[\"学习\"]', 't', 't'),
                 ('2026-12-02', '开会卡住了', '[\"工作\"]', 't', 't')",
                params![],
            )
            .unwrap();
        }
        let all = list_diaries(&db, None, None, None, None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].date, "2026-12-02");

        let tagged = list_diaries(&db, None, None, Some("学习".into()), None).unwrap();
        assert_eq!(tagged.len(), 1);
        assert_eq!(tagged[0].content, "学了 Rust");

        let found = list_diaries(&db, None, None, None, Some("卡住".into())).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].date, "2026-12-02");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_date_is_rejected() {
        let (db, dir) = temp_db("invalid");
        assert!(get_diary(&db, "2026/12/02").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
