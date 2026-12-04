//! 数据安全中心：自动备份、手动备份与恢复、全量 JSON 导出导入、软删除回收站。
//!
//! 口径：
//! - 备份文件放 `<data_dir>/backups/`，命名 `shiji-YYYYMMDD-HHmmss.db`，保留 `backup_keep` 份（默认 30）。
//! - 恢复前先给当前库留一份 `shiji-before-restore-*.db`，替换文件后校验 `user_version` 与 `integrity_check`。
//! - 导出剔除 `ai_*` 配置，密钥永远不进导出文件。
//! - 回收站保留 30 天，启动时清理过期项。

use crate::db::{now_iso, off_main, setting_get, setting_set, AppError, CmdResult, Db, TABLES};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OpenFlags};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const BACKUP_PREFIX: &str = "shiji-";
const BACKUP_EXT: &str = ".db";
const DEFAULT_KEEP: i64 = 30;
const TRASH_DAYS: i64 = 30;

// ============ 备份 ============

#[derive(Debug, Serialize, Clone)]
pub struct BackupEntry {
    pub name: String,
    pub size: i64,
    /// 文件名里的时间戳（本地时间，`YYYY-MM-DD HH:MM:SS`）
    pub created_at: String,
    pub kind: String,
}

#[derive(Debug, Serialize)]
pub struct RestoreOutcome {
    pub from: String,
    pub safety: String,
    pub tables: Vec<TableCount>,
}

#[derive(Debug, Serialize, Clone)]
pub struct TableCount {
    pub name: String,
    pub rows: i64,
}

fn backup_dir(db: &Db) -> CmdResult<PathBuf> {
    let dir = db.backup_dir();
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn stamp_name(prefix: &str) -> String {
    format!(
        "{prefix}-{}{BACKUP_EXT}",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    )
}

fn unique_path(dir: &Path, prefix: &str) -> PathBuf {
    let mut path = dir.join(stamp_name(prefix));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!(
            "{prefix}-{}-{n}{BACKUP_EXT}",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ));
        n += 1;
    }
    path
}

/// 用 `VACUUM INTO` 落一份一致的库副本（WAL 下在线安全）。
fn write_backup_file(db: &Db, prefix: &str) -> CmdResult<String> {
    let dir = backup_dir(db)?;
    let path = unique_path(&dir, prefix);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| prefix.to_string());
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute("VACUUM INTO ?1", params![path.to_string_lossy()])?;
    }
    Ok(name)
}

fn read_dir_entries(db: &Db) -> CmdResult<Vec<BackupEntry>> {
    let dir = backup_dir(db)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(BACKUP_PREFIX) || !name.ends_with(BACKUP_EXT) {
            continue;
        }
        let meta = entry.metadata()?;
        let kind = if name.contains("-before-") {
            "safety"
        } else {
            "auto"
        };
        out.push(BackupEntry {
            created_at: pretty_stamp(&name),
            size: meta.len() as i64,
            name,
            kind: kind.into(),
        });
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(out)
}

/// `shiji-20261202-183000.db` → `2026-12-02 18:30:00`；解析不了就原样给名字。
fn pretty_stamp(name: &str) -> String {
    let digits: String = name
        .trim_start_matches(BACKUP_PREFIX)
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if digits.len() >= 15 {
        let (d, t) = digits.split_at(8);
        let (y, m, day) = (&d[0..4], &d[4..6], &d[6..8]);
        let hh = t.get(1..3).unwrap_or("00");
        let mm = t.get(3..5).unwrap_or("00");
        let ss = t.get(5..7).unwrap_or("00");
        format!("{y}-{m}-{day} {hh}:{mm}:{ss}")
    } else {
        name.to_string()
    }
}

fn keep_count(conn: &Connection) -> i64 {
    setting_get(conn, "backup_keep")
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v >= 1)
        .unwrap_or(DEFAULT_KEEP)
}

/// 只保留最近 N 份自动备份；恢复前的安全副本单独计，不参与淘汰。
fn prune_backups(db: &Db, keep: i64) -> CmdResult<usize> {
    let entries = read_dir_entries(db)?;
    let mut autos: Vec<&BackupEntry> = entries.iter().filter(|e| e.kind == "auto").collect();
    autos.sort_by(|a, b| b.name.cmp(&a.name));
    let mut removed = 0;
    for old in autos.into_iter().skip(keep.max(1) as usize) {
        let path = backup_dir(db)?.join(&old.name);
        if std::fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// 每日首次启动备份一次；失败不影响启动。
pub fn daily_backup_if_needed(db: &Db) -> CmdResult<bool> {
    let enabled = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let keep = keep_count(&conn);
        let on = setting_get(&conn, "backup_enabled")
            .ok()
            .flatten()
            .map(|v| v != "false")
            .unwrap_or(true);
        let last = setting_get(&conn, "last_backup_at").ok().flatten();
        let today = crate::db::today();
        (on, last, keep, today)
    };
    let (on, last, keep, today) = enabled;
    if !on {
        return Ok(false);
    }
    if last.as_deref().map(|v| v.starts_with(&today)).unwrap_or(false) {
        return Ok(false);
    }
    write_backup_file(db, "shiji")?;
    prune_backups(db, keep)?;
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        setting_set(&conn, "last_backup_at", &now_iso())?;
    }
    Ok(true)
}

#[tauri::command]
pub async fn backup_create(app: AppHandle) -> CmdResult<BackupEntry> {
    off_main(move || {
        let db = app.state::<Db>();
        let name = write_backup_file(&db, "shiji")?;
        let check = {
            let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
            let keep = keep_count(&conn);
            setting_set(&conn, "last_backup_at", &now_iso())?;
            keep
        };
        prune_backups(&db, check)?;
        read_dir_entries(&db)?
            .into_iter()
            .find(|e| e.name == name)
            .ok_or_else(|| AppError("备份已生成但未在列表中读到".into()))
    })
    .await
}

#[tauri::command]
pub fn backup_list(db: tauri::State<Db>) -> CmdResult<Vec<BackupEntry>> {
    read_dir_entries(db.inner())
}

fn backup_path(db: &Db, name: &str) -> CmdResult<PathBuf> {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(AppError("备份文件名不合法".into()));
    }
    let path = db.backup_dir().join(name);
    if !path.is_file() {
        return Err(AppError(format!("找不到备份文件：{name}")));
    }
    Ok(path)
}

fn file_version(path: &Path) -> CmdResult<(i64, String)> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let integrity: String =
        conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    Ok((version, integrity))
}

fn table_counts(conn: &Connection) -> CmdResult<Vec<TableCount>> {
    let mut out = Vec::new();
    for t in TABLES {
        let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?;
        out.push(TableCount {
            name: (*t).to_string(),
            rows: n,
        });
    }
    Ok(out)
}

/// 打开并校验一个库文件：版本必须与预期一致，且 integrity_check 为 ok。
fn open_checked(path: &Path, expect_version: i64) -> CmdResult<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if version != expect_version {
        return Err(AppError(format!(
            "库版本不符（期望 v{expect_version}，实际 v{version}）"
        )));
    }
    if check != "ok" {
        return Err(AppError(format!("库完整性校验失败（{check}）")));
    }
    Ok(conn)
}

/// 恢复：校验备份完整性 → 备份当前库 → 替换文件 → 重开连接 → 校验并统计。
fn restore(db: &Db, name: &str) -> CmdResult<RestoreOutcome> {
    let src = backup_path(db, name)?;
    let current_version = db.user_version()?;
    let (backup_version, integrity) = file_version(&src)?;
    if integrity != "ok" {
        return Err(AppError(format!(
            "备份文件校验失败（{integrity}），未做任何改动"
        )));
    }
    if backup_version > current_version {
        return Err(AppError(format!(
            "备份来自更高版本（v{backup_version}），当前应用是 v{current_version}，请先升级应用"
        )));
    }
    if backup_version < current_version {
        return Err(AppError(format!(
            "备份来自旧版本（v{backup_version}），当前库是 v{current_version}；跨版本请改用 JSON 导出文件"
        )));
    }

    let safety = write_backup_file(db, "shiji-before-restore")?;
    let main = db.data_dir().join("shiji.db");
    let safety_path = db.backup_dir().join(&safety);

    let mut guard = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    guard.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    // 先换成内存库，把 shiji.db 的文件句柄释放掉；否则替换文件后重开会报 database is locked
    *guard = Connection::open_in_memory()?;
    let _ = std::fs::remove_file(db.data_dir().join("shiji.db-wal"));
    let _ = std::fs::remove_file(db.data_dir().join("shiji.db-shm"));

    let swap = (|| -> CmdResult<Connection> {
        std::fs::copy(&src, &main)?;
        open_checked(&main, current_version)
    })();

    match swap {
        Ok(fresh) => {
            let counts = table_counts(&fresh)?;
            *guard = fresh;
            Ok(RestoreOutcome {
                from: name.to_string(),
                safety,
                tables: counts,
            })
        }
        Err(e) => {
            // 回滚到恢复前副本，保证应用还能用
            let _ = std::fs::copy(&safety_path, &main);
            if let Ok(fresh) = open_checked(&main, current_version) {
                *guard = fresh;
            }
            Err(AppError(format!("恢复失败，已回滚到恢复前状态：{}", e.0)))
        }
    }
}

#[tauri::command]
pub async fn backup_restore(app: AppHandle, name: String) -> CmdResult<RestoreOutcome> {
    off_main(move || {
        let db = app.state::<Db>();
        restore(&db, &name)
    })
    .await
}

// ============ 全量导出 / 导入 ============

#[derive(Debug, Serialize)]
pub struct ExportOutcome {
    pub path: String,
    pub bytes: i64,
    pub tables: Vec<TableCount>,
    pub schema_version: i64,
}

#[derive(Debug, Serialize)]
pub struct ImportPreview {
    pub schema_version: i64,
    pub current_version: i64,
    pub exported_at: String,
    pub tables: Vec<TableDiff>,
}

#[derive(Debug, Serialize)]
pub struct TableDiff {
    pub name: String,
    pub current: i64,
    pub incoming: i64,
}

#[derive(Debug, Serialize)]
pub struct ImportOutcome {
    pub tables: Vec<TableCount>,
    pub safety: String,
}

fn value_to_json(v: rusqlite::types::ValueRef<'_>) -> serde_json::Value {
    use rusqlite::types::ValueRef as V;
    match v {
        V::Null => serde_json::Value::Null,
        V::Integer(i) => serde_json::Value::from(i),
        V::Real(f) => serde_json::Value::from(f),
        V::Text(t) => serde_json::Value::from(String::from_utf8_lossy(t).to_string()),
        V::Blob(b) => serde_json::Value::from(String::from_utf8_lossy(b).to_string()),
    }
}

fn table_rows(conn: &Connection, table: &str) -> CmdResult<Vec<serde_json::Value>> {
    let mut stmt = conn.prepare(&format!("SELECT * FROM {table}"))?;
    let cols: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        // 导出不带走任何 ai_* 配置（密钥引用也在其中）
        if table == "Setting" {
            let key: Option<String> = row.get(0).ok();
            if key.as_deref().map(|k| k.starts_with("ai_")).unwrap_or(false) {
                continue;
            }
        }
        let mut obj = serde_json::Map::new();
        for (i, name) in cols.iter().enumerate() {
            obj.insert(name.clone(), value_to_json(row.get_ref(i)?));
        }
        out.push(serde_json::Value::Object(obj));
    }
    Ok(out)
}

fn build_export(db: &Db) -> CmdResult<String> {
    let version = db.user_version()?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut tables = serde_json::Map::new();
    for t in TABLES {
        let mut rows = table_rows(&conn, t)?;
        if *t == "Setting" {
            rows.retain(|r| {
                !r.get("key")
                    .and_then(|k| k.as_str())
                    .map(|k| k.starts_with("ai_"))
                    .unwrap_or(false)
            });
        }
        tables.insert((*t).to_string(), serde_json::Value::Array(rows));
    }
    let doc = serde_json::json!({
        "app": "shiji",
        "schema_version": version,
        "exported_at": now_iso(),
        "tables": serde_json::Value::Object(tables),
    });
    Ok(serde_json::to_string_pretty(&doc).map_err(|e| AppError(e.to_string()))?)
}

/// 导出到指定路径；路径由前端另存对话框给出。
pub fn export_to(db: &Db, path: &str) -> CmdResult<ExportOutcome> {
    if path.trim().is_empty() {
        return Err(AppError("请选择导出位置".into()));
    }
    let json = build_export(db)?;
    let target = PathBuf::from(path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, json.as_bytes())?;
    let schema_version = db.user_version()?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    Ok(ExportOutcome {
        path: target.to_string_lossy().to_string(),
        bytes: json.len() as i64,
        tables: table_counts(&conn)?,
        schema_version,
    })
}

#[tauri::command]
pub async fn export_all(app: AppHandle, path: String) -> CmdResult<ExportOutcome> {
    off_main(move || {
        let db = app.state::<Db>();
        export_to(&db, &path)
    })
    .await
}

struct ParsedImport {
    schema_version: i64,
    exported_at: String,
    tables: serde_json::Map<String, serde_json::Value>,
}

fn parse_import(path: &str) -> CmdResult<ParsedImport> {
    let raw = std::fs::read_to_string(path)?;
    let doc: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| AppError(format!("不是合法的导出文件：{e}")))?;
    let schema_version = doc
        .get("schema_version")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| AppError("导出文件缺少 schema_version".into()))?;
    let exported_at = doc
        .get("exported_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let tables = doc
        .get("tables")
        .and_then(|v| v.as_object())
        .ok_or_else(|| AppError("导出文件缺少 tables".into()))?
        .clone();
    Ok(ParsedImport {
        schema_version,
        exported_at,
        tables,
    })
}

pub fn inspect_import(db: &Db, path: &str) -> CmdResult<ImportPreview> {
    let parsed = parse_import(path)?;
    let current_version = db.user_version()?;
    if parsed.schema_version > current_version {
        return Err(AppError(format!(
            "导出文件来自更高版本（v{}），当前应用是 v{current_version}，请先升级应用",
            parsed.schema_version
        )));
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut tables = Vec::new();
    for t in TABLES {
        let current: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?;
        let incoming = parsed
            .tables
            .get(*t)
            .and_then(|v| v.as_array())
            .map(|a| a.len() as i64)
            .unwrap_or(0);
        tables.push(TableDiff {
            name: (*t).to_string(),
            current,
            incoming,
        });
    }
    Ok(ImportPreview {
        schema_version: parsed.schema_version,
        current_version,
        exported_at: parsed.exported_at,
        tables,
    })
}

#[tauri::command]
pub async fn import_inspect(app: AppHandle, path: String) -> CmdResult<ImportPreview> {
    off_main(move || {
        let db = app.state::<Db>();
        inspect_import(&db, &path)
    })
    .await
}

fn json_to_value(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Integer(if *b { 1 } else { 0 }),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(i) => Value::Integer(i),
            None => Value::Real(n.as_f64().unwrap_or(0.0)),
        },
        serde_json::Value::String(s) => Value::Text(s.clone()),
        other => Value::Text(other.to_string()),
    }
}

fn table_columns(conn: &Connection, table: &str) -> CmdResult<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(cols)
}

fn insert_rows(
    conn: &Connection,
    table: &str,
    rows: &[serde_json::Value],
) -> CmdResult<usize> {
    if rows.is_empty() {
        return Ok(0);
    }
    let cols = table_columns(conn, table)?;
    let mut written = 0;
    for row in rows {
        let obj = match row.as_object() {
            Some(o) => o,
            None => continue,
        };
        let keys: Vec<&String> = cols
            .iter()
            .filter(|c| obj.contains_key(c.as_str()))
            .collect();
        if keys.is_empty() {
            continue;
        }
        let placeholders = vec!["?"; keys.len()].join(", ");
        let sql = format!(
            "INSERT INTO {table}({}) VALUES({placeholders})",
            keys.iter()
                .map(|k| k.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let values: Vec<Value> = keys
            .iter()
            .map(|k| json_to_value(&row[k.as_str()]))
            .collect();
        conn.execute(&sql, params_from_iter(values))?;
        written += 1;
    }
    Ok(written)
}

pub fn apply_import(db: &Db, path: &str) -> CmdResult<ImportOutcome> {
    let parsed = parse_import(path)?;
    let current_version = db.user_version()?;
    if parsed.schema_version > current_version {
        return Err(AppError(format!(
            "导出文件来自更高版本（v{}），当前应用是 v{current_version}，请先升级应用",
            parsed.schema_version
        )));
    }
    let safety = write_backup_file(db, "shiji-before-import")?;
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    // 先清子表再清父表，避免外键约束报错
    for t in TABLES.iter().rev() {
        tx.execute(&format!("DELETE FROM {t}"), [])?;
    }
    for t in TABLES {
        let rows = parsed
            .tables
            .get(*t)
            .and_then(|v| v.as_array())
            .map(|v| v.to_vec())
            .unwrap_or_default();
        insert_rows(&tx, t, &rows)?;
    }
    let _ = tx.execute("DELETE FROM sqlite_sequence", []);
    tx.commit()?;
    let counts = table_counts(&conn)?;
    Ok(ImportOutcome {
        tables: counts,
        safety,
    })
}

#[tauri::command]
pub async fn import_all(app: AppHandle, path: String) -> CmdResult<ImportOutcome> {
    off_main(move || {
        let db = app.state::<Db>();
        apply_import(&db, &path)
    })
    .await
}

// ============ 回收站 ============

#[derive(Debug, Serialize, Clone)]
pub struct TrashItem {
    /// path / milestone / skill / review / diary / weekly
    pub entity: String,
    pub entity_label: String,
    pub id: i64,
    pub title: String,
    pub subtitle: String,
    pub deleted_at: String,
    pub days_left: i64,
}

fn days_left(deleted_at: &str) -> i64 {
    let at = chrono::DateTime::parse_from_rfc3339(deleted_at)
        .map(|d| d.with_timezone(&chrono::Local))
        .map_err(|_| ())
        .or_else(|_| {
            let day = &deleted_at[..deleted_at.len().min(10)];
            chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
                .map(|d| d.and_hms_opt(0, 0, 0).expect("零点合法"))
                .map(|naive| naive.and_local_timezone(chrono::Local).unwrap())
                .map_err(|_| ())
        });
    match at {
        Ok(at) => {
            let gone = chrono::Local::now().signed_duration_since(at);
            (TRASH_DAYS - gone.num_days()).max(0)
        }
        Err(_) => TRASH_DAYS,
    }
}

fn collect_trash(conn: &Connection) -> CmdResult<Vec<TrashItem>> {
    let mut out = Vec::new();
    let mut push = |entity: &str, label: &str, id: i64, title: String, subtitle: String, at: String| {
        out.push(TrashItem {
            entity: entity.into(),
            entity_label: label.into(),
            id,
            title,
            subtitle,
            days_left: days_left(&at),
            deleted_at: at,
        });
    };

    let mut stmt = conn.prepare(
        "SELECT id, title, COALESCE(type, ''), deleted_at FROM Path WHERE deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, ty, at) = row?;
        push("path", "学习路径", id, title, ty, at);
    }

    let mut stmt = conn.prepare(
        "SELECT m.id, m.title, COALESCE(p.title, ''), m.deleted_at FROM Milestone m
         LEFT JOIN Path p ON p.id = m.path_id WHERE m.deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, path, at) = row?;
        push("milestone", "里程碑", id, title, path, at);
    }

    let mut stmt =
        conn.prepare("SELECT id, name, COALESCE(radar_group, ''), deleted_at FROM Skill WHERE deleted_at IS NOT NULL")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, group, at) = row?;
        push("skill", "技能", id, title, group, at);
    }

    let mut stmt = conn.prepare(
        "SELECT id, COALESCE(NULLIF(front, ''), source_ref), COALESCE(due_date, ''), deleted_at
         FROM ReviewCard WHERE deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, due, at) = row?;
        push("review", "复习卡", id, title, due, at);
    }

    let mut stmt = conn.prepare(
        "SELECT id, substr(replace(content, char(10), ' '), 1, 40), date, deleted_at
         FROM Diary WHERE deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, date, at) = row?;
        push("diary", "日记", id, title, date, at);
    }

    let mut stmt = conn.prepare(
        "SELECT id, week_start, week_end, deleted_at FROM WeeklyReport WHERE deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, start, end, at) = row?;
        push("weekly", "周报", id, start, end, at);
    }

    let mut stmt = conn.prepare(
        "SELECT id, title, start_date || ' ~ ' || end_date, deleted_at
         FROM Plan WHERE deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, range, at) = row?;
        push("plan", "计划", id, title, range, at);
    }

    let mut stmt = conn.prepare(
        "SELECT id, COALESCE(NULLIF(plan_title, ''), '自由专注'),
                mode || ' · ' || duration || ' 分钟', deleted_at
         FROM TimerRecord WHERE deleted_at IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (id, title, subtitle, at) = row?;
        push("timer", "专注记录", id, title, subtitle, at);
    }

    out.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
    Ok(out)
}

pub fn list_trash(db: &Db) -> CmdResult<Vec<TrashItem>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    collect_trash(&conn)
}

#[tauri::command]
pub fn trash_list(db: tauri::State<Db>) -> CmdResult<Vec<TrashItem>> {
    list_trash(db.inner())
}

fn table_of(entity: &str) -> CmdResult<(&'static str, &'static str)> {
    match entity {
        "path" => Ok(("Path", "学习路径")),
        "milestone" => Ok(("Milestone", "里程碑")),
        "skill" => Ok(("Skill", "技能")),
        "review" => Ok(("ReviewCard", "复习卡")),
        "diary" => Ok(("Diary", "日记")),
        "weekly" => Ok(("WeeklyReport", "周报")),
        "plan" => Ok(("Plan", "计划")),
        "timer" => Ok(("TimerRecord", "专注记录")),
        other => Err(AppError(format!("未知的回收站类型：{other}"))),
    }
}

pub fn restore_trash(db: &Db, entity: &str, id: i64) -> CmdResult<()> {
    let (table, _) = table_of(entity)?;
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let changed = tx.execute(
        &format!("UPDATE {table} SET deleted_at = NULL WHERE id = ?1"),
        params![id],
    )?;
    if changed == 0 {
        return Err(AppError("回收站里找不到这一项".into()));
    }
    // 恢复路径时，一并恢复它名下的里程碑
    if entity == "path" {
        tx.execute(
            "UPDATE Milestone SET deleted_at = NULL WHERE path_id = ?1",
            params![id],
        )?;
    }
    // 恢复里程碑时，父路径已删则不允许孤儿恢复
    if entity == "milestone" {
        let still_deleted: i64 = tx.query_row(
            "SELECT COUNT(*) FROM Milestone m JOIN Path p ON p.id = m.path_id
             WHERE m.id = ?1 AND m.deleted_at IS NULL AND p.deleted_at IS NOT NULL",
            params![id],
            |r| r.get(0),
        )?;
        if still_deleted > 0 {
            tx.rollback().ok();
            return Err(AppError("所属路径还在回收站里，请先恢复路径".into()));
        }
    }
    tx.commit()?;
    Ok(())
}

#[tauri::command]
pub fn trash_restore(db: tauri::State<Db>, entity: String, id: i64) -> CmdResult<()> {
    restore_trash(db.inner(), &entity, id)
}

/// 物理清理超过保留期的项；`days` 传 0 表示清空回收站。
pub fn purge_trash(db: &Db, days: i64) -> CmdResult<usize> {
    let cutoff = if days <= 0 {
        now_iso()
    } else {
        (chrono::Local::now() - chrono::Duration::days(days)).to_rfc3339()
    };
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let mut removed = 0;
    for t in [
        "ReviewLog",
        "Milestone",
        "ReviewCard",
        "Diary",
        "WeeklyReport",
        "Plan",
        "Path",
        "Skill",
    ] {
        // ReviewLog 跟随卡片级联，这里只清有 deleted_at 列的表
        if t == "ReviewLog" {
            continue;
        }
        removed += tx.execute(
            &format!("DELETE FROM {t} WHERE deleted_at IS NOT NULL AND deleted_at < ?1"),
            params![cutoff],
        )?;
    }
    tx.commit()?;
    Ok(removed)
}

#[tauri::command]
pub fn trash_purge(db: tauri::State<Db>, days: Option<i64>) -> CmdResult<usize> {
    purge_trash(db.inner(), days.unwrap_or(TRASH_DAYS))
}

/// 启动时清过期回收站项，失败不阻塞启动。
pub fn purge_expired_on_start(db: &Db) {
    let _ = purge_trash(db, TRASH_DAYS);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (Db, PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-backup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn seed(db: &Db) {
        let conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO Path(title, type, status) VALUES('统计课程','course','active')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Milestone(path_id, title, ord) VALUES(1,'第一章',1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Diary(date, content, tags, created_at, updated_at)
             VALUES('2026-12-02','今天学了点','[]','t','t')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Setting(key, value) VALUES('ai_api_key','sk-secret')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Setting(key, value) VALUES('vault_path','/tmp/vault')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn backup_creates_file_and_lists_it() {
        let (db, dir) = temp_db("create");
        seed(&db);
        let name = write_backup_file(&db, "shiji").unwrap();
        assert!(name.starts_with("shiji-"));
        let list = read_dir_entries(&db).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].size > 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn restore_brings_back_deleted_rows() {
        let (db, dir) = temp_db("restore");
        seed(&db);
        let name = write_backup_file(&db, "shiji").unwrap();
        {
            let conn = db.0.lock().unwrap();
            conn.execute("DELETE FROM Milestone", []).unwrap();
            conn.execute("DELETE FROM Path", []).unwrap();
        }
        let outcome = restore(&db, &name).unwrap();
        assert!(outcome.safety.starts_with("shiji-before-restore-"));
        let conn = db.0.lock().unwrap();
        let paths: i64 = conn
            .query_row("SELECT COUNT(*) FROM Path", [], |r| r.get(0))
            .unwrap();
        assert_eq!(paths, 1, "恢复后路径应回来");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn restore_rejects_missing_backup() {
        let (db, dir) = temp_db("missing");
        assert!(restore(&db, "shiji-19700101-000000.db").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn export_omits_ai_settings_and_round_trips() {
        let (db, dir) = temp_db("export");
        seed(&db);
        let export_path = dir.join("dump.json");
        let out = export_to(&db, export_path.to_str().unwrap()).unwrap();
        assert!(out.bytes > 0);
        let raw = std::fs::read_to_string(&export_path).unwrap();
        assert!(!raw.contains("sk-secret"), "导出文件不得包含 API key");
        assert!(raw.contains("vault_path"), "非 ai_ 配置应保留");

        {
            let conn = db.0.lock().unwrap();
            conn.execute("DELETE FROM Path", []).unwrap();
            conn.execute("DELETE FROM Milestone", []).unwrap();
        }
        let preview = inspect_import(&db, export_path.to_str().unwrap()).unwrap();
        let path_diff = preview.tables.iter().find(|t| t.name == "Path").unwrap();
        assert_eq!(path_diff.current, 0);
        assert_eq!(path_diff.incoming, 1);

        let outcome = apply_import(&db, export_path.to_str().unwrap()).unwrap();
        assert!(outcome.safety.starts_with("shiji-before-import-"));
        let conn = db.0.lock().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM Path", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn soft_delete_feeds_trash_and_restore() {
        let (db, dir) = temp_db("trash");
        seed(&db);
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE Path SET deleted_at = ?1 WHERE id = 1",
                params![now_iso()],
            )
            .unwrap();
            conn.execute(
                "UPDATE Milestone SET deleted_at = ?1 WHERE path_id = 1",
                params![now_iso()],
            )
            .unwrap();
        }
        let conn = db.0.lock().unwrap();
        let items = collect_trash(&conn).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].days_left, TRASH_DAYS);
        drop(conn);

        restore_trash(&db, "path", 1).unwrap();
        let conn = db.0.lock().unwrap();
        let left = collect_trash(&conn).unwrap();
        assert!(left.is_empty(), "恢复路径应连带恢复里程碑");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn purge_removes_only_expired_items() {
        let (db, dir) = temp_db("purge");
        seed(&db);
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE Path SET deleted_at = '2020-01-01T00:00:00+08:00' WHERE id = 1",
                [],
            )
            .unwrap();
        }
        let removed = purge_trash(&db, TRASH_DAYS).unwrap();
        assert_eq!(removed, 1);
        let conn = db.0.lock().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM Path", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn daily_backup_runs_once_per_day() {
        let (db, dir) = temp_db("daily");
        seed(&db);
        assert!(daily_backup_if_needed(&db).unwrap());
        assert!(!daily_backup_if_needed(&db).unwrap(), "同一天不重复备份");
        assert_eq!(read_dir_entries(&db).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
