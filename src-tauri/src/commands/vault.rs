use crate::db::{AppError, CmdResult, Db};
use crate::vault::{self, conflict, scanner, writer, VaultStatus};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::FsExt;

#[tauri::command]
pub fn vault_status(db: State<Db>) -> CmdResult<VaultStatus> {
    Ok(vault::current_status(&db))
}

/// 选择 vault 目录：只允许目录选择框，保存前校验可读。
#[tauri::command]
pub fn vault_pick(app: AppHandle, db: State<Db>) -> CmdResult<VaultStatus> {
    let picked = app.dialog().file().blocking_pick_folder();
    match picked {
        Some(p) => {
            let path = p.to_string();
            let pb = std::path::PathBuf::from(&path);
            if !vault::readable_dir(&pb) {
                return Ok(VaultStatus::Error {
                    path: Some(path),
                    message: "目录不可读".into(),
                });
            }
            // 运行时授权：fs scope 只放开用户所选的笔记目录
            let _ = app.fs_scope().allow_directory(&pb, true);
            vault::save_vault_path(&db, &path)?;
            // 更换路径后自动重扫；NoteLink 按 rel_path 匹配，不丢旧关联
            let _ = scanner::scan(&db, &pb, Some(&app));
            Ok(VaultStatus::Connected { path })
        }
        None => Ok(vault::current_status(&db)), // 用户取消：保持原状态
    }
}

/// 全量扫描 vault，返回处理的 markdown 文件数。
#[tauri::command]
pub fn vault_scan(app: AppHandle, db: State<Db>) -> CmdResult<usize> {
    let vault = vault::vault_path_from_settings(&db)?;
    scanner::scan(&db, &vault, Some(&app))
}

#[derive(Debug, Serialize)]
pub struct NoteLinkRow {
    pub id: i64,
    pub vault_rel_path: String,
    pub entity_type: String,
    pub entity_id: i64,
    pub hash: String,
    pub updated_at: String,
}

/// 关联展示：列出平台维护的笔记指针（只含相对路径与 hash，不含正文）。
#[tauri::command]
pub fn note_links(db: State<Db>) -> CmdResult<Vec<NoteLinkRow>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, vault_rel_path, entity_type, entity_id, hash, updated_at
         FROM NoteLink ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(NoteLinkRow {
            id: r.get(0)?,
            vault_rel_path: r.get(1)?,
            entity_type: r.get(2)?,
            entity_id: r.get(3)?,
            hash: r.get(4)?,
            updated_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 写回 frontmatter 字段；hash 不一致时返回 conflict，由前端弹窗二选一。
#[tauri::command]
pub fn vault_write(
    db: State<Db>,
    rel_path: String,
    fields: HashMap<String, String>,
) -> CmdResult<writer::WriteResult> {
    let vault = vault::vault_path_from_settings(&db)?;
    writer::write_fields(&db, &vault, &rel_path, &fields, false)
}

#[tauri::command]
pub fn vault_resolve_conflict(
    db: State<Db>,
    rel_path: String,
    choice: String,
    pending_fields: Option<HashMap<String, String>>,
) -> CmdResult<()> {
    let vault = vault::vault_path_from_settings(&db)?;
    let choice = match choice.as_str() {
        "keep-platform" => conflict::ConflictChoice::KeepPlatform,
        "keep-vault" => conflict::ConflictChoice::KeepVault,
        "cancel" => conflict::ConflictChoice::Cancel,
        _ => return Err(AppError("未知的冲突处理方式".into())),
    };
    conflict::resolve(&db, &vault, &rel_path, choice, pending_fields)
}
