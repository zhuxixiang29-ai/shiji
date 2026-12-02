use crate::db::{setting_get as db_get, setting_set as db_set, AppError, CmdResult, Db};
use tauri::State;

#[tauri::command]
pub fn setting_get(db: State<Db>, key: String) -> CmdResult<Option<String>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    db_get(&conn, &key)
}

#[tauri::command]
pub fn setting_set(db: State<Db>, key: String, value: String) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    db_set(&conn, &key, &value)
}
