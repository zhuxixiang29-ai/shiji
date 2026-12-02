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

fn query_by_id(conn: &Connection, id: i64) -> CmdResult<Option<Diary>> {
    let mut stmt = conn.prepare(
        "SELECT id, date, content, tags, created_at, updated_at FROM Diary WHERE id = ?1",
    )?;
    let mut rows = stmt.query(params![id])?;
    match rows.next()? {
        Some(r) => Ok(Some(row_to_diary(r)?)),
        None => Ok(None),
    }
}

pub fn create_diary(db: &Db, date: &str, content: &str, tags: Vec<String>) -> CmdResult<Diary> {
    valid_date(date)?;
    let tags = normalize_tags(tags);
    let tags_json = serde_json::to_string(&tags)
        .map_err(|e| AppError(format!("标签序列化失败: {e}")))?;
    let now = now_iso();
    let id = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "INSERT INTO Diary(date, content, tags, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?4)",
            params![date, content, tags_json, now],
        )?;
        conn.last_insert_rowid()
    };
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    query_by_id(&conn, id)?.ok_or_else(|| AppError("日记创建后未能读回".into()))
}

pub fn update_diary(db: &Db, id: i64, content: &str, tags: Vec<String>) -> CmdResult<Diary> {
    let tags = normalize_tags(tags);
    let tags_json = serde_json::to_string(&tags)
        .map_err(|e| AppError(format!("标签序列化失败: {e}")))?;
    let now = now_iso();
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let changed = conn.execute(
            "UPDATE Diary SET content = ?2, tags = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, content, tags_json, now],
        )?;
        if changed == 0 {
            return Err(AppError("找不到这条日记".into()));
        }
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    query_by_id(&conn, id)?.ok_or_else(|| AppError("日记保存后未能读回".into()))
}

/// 软删除：进回收站，可在设置页恢复。
pub fn delete_diary(db: &Db, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE Diary SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_iso()],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这条日记".into()));
    }
    Ok(())
}

pub fn list_diaries(
    db: &Db,
    start_date: Option<String>,
    end_date: Option<String>,
    tag: Option<String>,
    keyword: Option<String>,
) -> CmdResult<Vec<Diary>> {
    let mut sql = String::from(
        "SELECT id, date, content, tags, created_at, updated_at FROM Diary WHERE deleted_at IS NULL",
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
pub fn diary_create(db: State<Db>, date: String, content: String, tags: Vec<String>) -> CmdResult<Diary> {
    create_diary(db.inner(), &date, &content, tags)
}

#[tauri::command]
pub fn diary_update(db: State<Db>, id: i64, content: String, tags: Vec<String>) -> CmdResult<Diary> {
    update_diary(db.inner(), id, &content, tags)
}

#[tauri::command]
pub fn diary_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    delete_diary(db.inner(), id)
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

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-diary-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    #[test]
    fn diary_create_allows_multiple_entries_and_update_delete() {
        let (db, dir) = temp_db("entries");
        let first = create_diary(&db, "2026-12-02", "学习条目", vec!["学习".into()]).unwrap();
        let saved = update_diary(&db, first.id, "学习条目已改", vec!["学习".into()]).unwrap();
        assert_eq!(saved.content, "学习条目已改");
        assert_eq!(saved.created_at, first.created_at);

        let second = create_diary(&db, "2026-12-02", "工作条目", vec!["工作".into()]).unwrap();
        assert_ne!(second.id, first.id);
        let all = list_diaries(&db, None, None, None, None).unwrap();
        assert_eq!(all.len(), 2, "同一天应保留两条日记");

        delete_diary(&db, first.id).unwrap();
        let left = list_diaries(&db, None, None, None, None).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, second.id);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn diary_list_filters_by_date_tag_and_keyword() {
        let (db, dir) = temp_db("list");
        create_diary(&db, "2026-12-01", "学了 Rust", vec!["学习".into()]).unwrap();
        create_diary(&db, "2026-12-02", "开会卡住了", vec!["工作".into()]).unwrap();
        create_diary(&db, "2026-12-02", "晚饭后散步", vec!["生活".into()]).unwrap();

        let all = list_diaries(&db, None, None, None, None).unwrap();
        assert_eq!(all.len(), 3);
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
        assert!(create_diary(&db, "2026/12/02", "测试", vec![]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
