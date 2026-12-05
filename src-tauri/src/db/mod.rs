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

impl From<rust_xlsxwriter::XlsxError> for AppError {
    fn from(e: rust_xlsxwriter::XlsxError) -> Self {
        AppError(format!("表格写入失败: {e}"))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError(format!("文件错误: {e}"))
    }
}

pub type CmdResult<T> = Result<T, AppError>;

/// 把耗时的活挪出主线程。
///
/// Tauri 的同步命令在主线程执行，命令里做全量扫描、大文件读写或等对话框，
/// 会把事件循环一起堵住，窗口表现为「点了没反应 / 卡死」。
pub async fn off_main<F, R>(f: F) -> CmdResult<R>
where
    F: FnOnce() -> CmdResult<R> + Send + 'static,
    R: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError(format!("后台任务异常：{e}")))?
}

/// 数据库里的全部业务表，按父子顺序排列（父在前），备份/导出/恢复共用。
/// `Setting` 放在最后：恢复时先清业务数据，再覆盖配置。
pub const TABLES: &[&str] = &[
    "Domain",
    "Goal",
    "GoalMetric",
    "Skill",
    "Path",
    "Milestone",
    "ReviewCard",
    "ReviewLog",
    "StudySession",
    "NoteLink",
    "Note",
    "ImportRecord",
    "Diary",
    "WeeklyReport",
    "BusinessLine",
    "ReportProfile",
    "Plan",
    "Tag",
    "PlanTag",
    "PlanEvent",
    "TimerRecord",
    "Reminder",
    "Retro",
    "Template",
    "TemplateItem",
    "Setting",
];

/// SQLite 连接句柄（单用户本地应用，Mutex 串行化即可）。
/// 第二个字段是数据目录，备份与导出需要它；.0 仍然是连接，保持既有调用不变。
pub struct Db(pub Mutex<Connection>, pub PathBuf);

impl Db {
    pub fn open(app_data_dir: PathBuf) -> CmdResult<Self> {
        std::fs::create_dir_all(&app_data_dir)?;
        let conn = Connection::open(app_data_dir.join("shiji.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Db(Mutex::new(conn), app_data_dir);
        db.migrate()?;
        Ok(db)
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.1
    }

    pub fn backup_dir(&self) -> PathBuf {
        self.1.join("backups")
    }

    pub fn user_version(&self) -> CmdResult<i64> {
        let conn = self.0.lock().map_err(|e| AppError(e.to_string()))?;
        Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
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
            include_str!("../../migrations/0004_data_safety_review.sql"),
            include_str!("../../migrations/0005_plan.sql"),
            include_str!("../../migrations/0006_plan_import.sql"),
            include_str!("../../migrations/0007_timer.sql"),
            include_str!("../../migrations/0008_note.sql"),
            include_str!("../../migrations/0009_weekly_form.sql"),
            include_str!("../../migrations/0010_plan_track_tags.sql"),
            include_str!("../../migrations/0011_goal.sql"),
            include_str!("../../migrations/0012_plan_tree.sql"),
            include_str!("../../migrations/0013_reminder.sql"),
            include_str!("../../migrations/0014_retro.sql"),
            include_str!("../../migrations/0015_template.sql"),
        ];
        if version >= MIGRATIONS.len() as i64 {
            return Ok(());
        }

        // 0012 要重建 Plan 表（放宽 status 的 CHECK），而 DROP TABLE Plan 会触发
        // TimerRecord.plan_id 的 ON DELETE SET NULL —— 外键开着的话，一次迁移就把
        // 所有专注记录的计划归属清空了。所以迁移期统一关掉外键检查，
        // 迁移完用 foreign_key_check 收尾：有问题就报错，不让脏数据进去。
        // PRAGMA foreign_keys 在事务里是空操作，必须在 BEGIN 之前设置。
        conn.pragma_update(None, "foreign_keys", "OFF")?;

        let mut outcome: CmdResult<()> = Ok(());
        for (i, sql) in MIGRATIONS.iter().enumerate() {
            let v = (i + 1) as i64;
            if version >= v {
                continue;
            }
            conn.execute_batch("BEGIN")?;
            match conn.execute_batch(sql) {
                Ok(()) => {
                    conn.pragma_update(None, "user_version", v)?;
                    conn.execute_batch("COMMIT")?;
                }
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    outcome = Err(AppError(format!("迁移 {v} 失败: {e}")));
                    break;
                }
            }
        }

        if outcome.is_ok() {
            let broken: i64 =
                conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
            if broken > 0 {
                outcome = Err(AppError(format!(
                    "迁移后有 {broken} 处外键对不上，已停止启动；请从备份恢复后再试"
                )));
            }
        }

        conn.pragma_update(None, "foreign_keys", "ON")?;
        outcome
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
