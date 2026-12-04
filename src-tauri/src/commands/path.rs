use crate::db::{now_iso, AppError, CmdResult, Db};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize, Clone)]
pub struct PathRow {
    pub id: i64,
    pub title: String,
    #[serde(rename = "type")]
    pub path_type: String,
    pub status: String,
    pub target_date: Option<String>,
    /// 所属目标；None = 还没挂目标
    pub goal_id: Option<i64>,
    /// project（项目）| stage（阶段）
    pub kind: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct Milestone {
    pub id: i64,
    pub path_id: i64,
    pub title: String,
    pub ord: i64,
    pub done: bool,
    pub due_date: Option<String>,
    pub next_action: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PathDetail {
    pub path: PathRow,
    pub milestones: Vec<Milestone>,
}

#[derive(Debug, Serialize)]
pub struct PathNextAction {
    pub path: PathRow,
    pub milestone: Option<Milestone>,
}

#[derive(Debug, Deserialize)]
pub struct PathCreate {
    pub title: String,
    #[serde(rename = "type")]
    pub path_type: String,
    pub status: Option<String>,
    pub target_date: Option<String>,
    /// 挂到哪个目标
    pub goal_id: Option<i64>,
    /// project | stage，不传按 project
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PathUpdate {
    pub id: i64,
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub path_type: Option<String>,
    pub status: Option<String>,
    pub target_date: Option<String>,
    /// 0 表示摘掉目标，不传表示不改
    pub goal_id: Option<i64>,
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MilestoneCreate {
    pub path_id: i64,
    pub title: String,
    pub due_date: Option<String>,
    pub next_action: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MilestoneUpdate {
    pub id: i64,
    pub title: Option<String>,
    pub due_date: Option<String>,
    pub next_action: Option<String>,
}

fn row_to_path(r: &rusqlite::Row) -> rusqlite::Result<PathRow> {
    Ok(PathRow {
        id: r.get(0)?,
        title: r.get(1)?,
        path_type: r.get(2)?,
        status: r.get(3)?,
        target_date: r.get(4)?,
        goal_id: r.get(5)?,
        kind: r.get(6)?,
    })
}

fn row_to_milestone(r: &rusqlite::Row) -> rusqlite::Result<Milestone> {
    Ok(Milestone {
        id: r.get(0)?,
        path_id: r.get(1)?,
        title: r.get(2)?,
        ord: r.get(3)?,
        done: r.get::<_, i64>(4)? != 0,
        due_date: r.get(5)?,
        next_action: r.get(6)?,
    })
}

const PATH_COLS: &str = "id, title, type, status, target_date, goal_id, kind";
const MS_COLS: &str = "id, path_id, title, ord, done, due_date, next_action";

#[tauri::command]
pub fn path_list(db: State<Db>, status: Option<String>) -> CmdResult<Vec<PathRow>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let sql = match status {
        Some(_) => format!(
            "SELECT {PATH_COLS} FROM Path WHERE deleted_at IS NULL AND status = ?1 ORDER BY id DESC"
        ),
        None => format!(
            "SELECT {PATH_COLS} FROM Path WHERE deleted_at IS NULL ORDER BY id DESC"
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = match status {
        Some(s) => stmt.query_map(params![s], row_to_path)?,
        None => stmt.query_map([], row_to_path)?,
    };
    Ok(rows.collect::<Result<_, _>>()?)
}

#[tauri::command]
pub fn path_get(db: State<Db>, id: i64) -> CmdResult<PathDetail> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let path = conn.query_row(
        &format!("SELECT {PATH_COLS} FROM Path WHERE id = ?1 AND deleted_at IS NULL"),
        params![id],
        row_to_path,
    )?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {MS_COLS} FROM Milestone WHERE path_id = ?1 AND deleted_at IS NULL ORDER BY ord, id"
    ))?;
    let milestones = stmt
        .query_map(params![id], row_to_milestone)?
        .collect::<Result<_, _>>()?;
    Ok(PathDetail { path, milestones })
}

#[tauri::command]
pub fn path_create(db: State<Db>, input: PathCreate) -> CmdResult<i64> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let goal_id = crate::commands::goal::check_goal(&conn, input.goal_id)?;
    let kind = match input.kind.as_deref() {
        None => "project".to_string(),
        Some(k) if matches!(k, "project" | "stage") => k.to_string(),
        Some(_) => return Err(AppError("项目类型只能是 project（项目）或 stage（阶段）".into())),
    };
    conn.execute(
        "INSERT INTO Path(title, type, status, target_date, goal_id, kind)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            input.title,
            input.path_type,
            input.status.unwrap_or_else(|| "active".into()),
            input.target_date,
            goal_id,
            kind
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn path_update(db: State<Db>, input: PathUpdate) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    if let Some(t) = input.title {
        conn.execute("UPDATE Path SET title = ?2 WHERE id = ?1", params![input.id, t])?;
    }
    if let Some(t) = input.path_type {
        conn.execute("UPDATE Path SET type = ?2 WHERE id = ?1", params![input.id, t])?;
    }
    if let Some(s) = input.status {
        conn.execute("UPDATE Path SET status = ?2 WHERE id = ?1", params![input.id, s])?;
    }
    if let Some(d) = input.target_date {
        conn.execute("UPDATE Path SET target_date = ?2 WHERE id = ?1", params![input.id, d])?;
    }
    if let Some(g) = input.goal_id {
        let goal_id = crate::commands::goal::check_goal(&conn, Some(g))?;
        conn.execute("UPDATE Path SET goal_id = ?2 WHERE id = ?1", params![input.id, goal_id])?;
    }
    if let Some(k) = input.kind {
        if !matches!(k.as_str(), "project" | "stage") {
            return Err(AppError("项目类型只能是 project（项目）或 stage（阶段）".into()));
        }
        conn.execute("UPDATE Path SET kind = ?2 WHERE id = ?1", params![input.id, k])?;
    }
    Ok(())
}

/// 软删除：路径与其里程碑一起进回收站，恢复时一起回来。
#[tauri::command]
pub fn path_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let tx = conn.transaction()?;
    let now = now_iso();
    let changed = tx.execute(
        "UPDATE Path SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这条路径".into()));
    }
    tx.execute(
        "UPDATE Milestone SET deleted_at = ?2 WHERE path_id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    tx.commit()?;
    Ok(())
}

#[tauri::command]
pub fn milestone_create(db: State<Db>, input: MilestoneCreate) -> CmdResult<i64> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let ord: i64 = conn.query_row(
        "SELECT COALESCE(MAX(ord), 0) + 1 FROM Milestone WHERE path_id = ?1",
        params![input.path_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO Milestone(path_id, title, ord, due_date, next_action) VALUES(?1, ?2, ?3, ?4, ?5)",
        params![input.path_id, input.title, ord, input.due_date, input.next_action],
    )?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn milestone_update(db: State<Db>, input: MilestoneUpdate) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    if let Some(t) = input.title {
        conn.execute("UPDATE Milestone SET title = ?2 WHERE id = ?1", params![input.id, t])?;
    }
    if let Some(d) = input.due_date {
        conn.execute("UPDATE Milestone SET due_date = ?2 WHERE id = ?1", params![input.id, d])?;
    }
    if let Some(n) = input.next_action {
        conn.execute("UPDATE Milestone SET next_action = ?2 WHERE id = ?1", params![input.id, n])?;
    }
    Ok(())
}

#[tauri::command]
pub fn milestone_toggle_done(db: State<Db>, id: i64, done: bool) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "UPDATE Milestone SET done = ?2, done_at = ?3 WHERE id = ?1",
        params![
            id,
            if done { 1 } else { 0 },
            if done { Some(now_iso()) } else { None }
        ],
    )?;
    Ok(())
}

#[tauri::command]
pub fn milestone_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE Milestone SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_iso()],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这个里程碑".into()));
    }
    Ok(())
}

/// 首页聚合：每条 active 路径的下一个未完成里程碑（按 ord 取第一个）。
#[tauri::command]
pub fn path_next_actions(db: State<Db>) -> CmdResult<Vec<PathNextAction>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {PATH_COLS} FROM Path WHERE status = 'active' AND deleted_at IS NULL ORDER BY id"
    ))?;
    let paths: Vec<PathRow> = stmt
        .query_map([], row_to_path)?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(paths.len());
    let mut ms_stmt = conn.prepare(&format!(
        "SELECT {MS_COLS} FROM Milestone
         WHERE path_id = ?1 AND done = 0 AND deleted_at IS NULL ORDER BY ord, id LIMIT 1"
    ))?;
    for path in paths {
        let milestone = ms_stmt
            .query_row(params![path.id], row_to_milestone)
            .ok();
        out.push(PathNextAction { path, milestone });
    }
    Ok(out)
}
