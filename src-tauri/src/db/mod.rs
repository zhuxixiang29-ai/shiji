use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Mutex;

/// 应用级错误：命令层统一序列化为字符串返回前端。
#[derive(Debug)]
pub struct AppError(pub String);

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl serde::Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError(format!("数据库错误: {e}"))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError(format!("文件错误: {e}"))
    }
}

pub type CmdResult<T> = Result<T, AppError>;

/// SQLite 连接句柄（单用户本地应用，Mutex 串行化即可）。
pub struct Db(pub Mutex<Connection>);

impl Db {
    pub fn open(app_data_dir: PathBuf) -> CmdResult<Self> {
        std::fs::create_dir_all(&app_data_dir)?;
        let conn = Connection::open(app_data_dir.join("shiji.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Db(Mutex::new(conn));
        db.migrate()?;
        Ok(db)
    }

    /// 迁移 runner：按 user_version 顺序应用 migrations/000N_*.sql，每个迁移一个事务。
    fn migrate(&self) -> CmdResult<()> {
        let conn = self.0.lock().map_err(|e| AppError(e.to_string()))?;
        let version: i64 =
            conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        const MIGRATIONS: &[&str] = &[
            include_str!("../../migrations/0001_init.sql"),
            include_str!("../../migrations/0002_diary_weekly.sql"),
            include_str!("../../migrations/0003_diary_entries.sql"),
        ];
        for (i, sql) in MIGRATIONS.iter().enumerate() {
            let v = (i + 1) as i64;
            if version < v {
                conn.execute_batch("BEGIN")?;
                let applied = conn.execute_batch(sql);
                match applied {
                    Ok(()) => {
                        conn.pragma_update(None, "user_version", v)?;
                        conn.execute_batch("COMMIT")?;
                    }
                    Err(e) => {
                        let _ = conn.execute_batch("ROLLBACK");
                        return Err(AppError(format!("迁移 {v} 失败: {e}")));
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn now_iso() -> String {
    chrono::Local::now().to_rfc3339()
}

/// Setting 表读写助手。
pub fn setting_get(conn: &Connection, key: &str) -> CmdResult<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM Setting WHERE key = ?1")?;
    let mut rows = stmt.query(params![key])?;
    Ok(rows.next()?.map(|r| r.get(0)).transpose()?)
}

pub fn setting_set(conn: &Connection, key: &str, value: &str) -> CmdResult<()> {
    conn.execute(
        "INSERT INTO Setting(key, value) VALUES(?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
