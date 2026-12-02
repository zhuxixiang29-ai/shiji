//! 冲突解决：保留平台（强制写回）/ 保留 vault（重扫更新 hash）/ 取消（不动）。

use super::scanner;
use super::{resolve_in_vault, sha256_hex};
use crate::db::{now_iso, AppError, CmdResult, Db};
use rusqlite::params;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictChoice {
    KeepPlatform,
    KeepVault,
    Cancel,
}

pub fn resolve(
    db: &Db,
    vault: &Path,
    rel: &str,
    choice: ConflictChoice,
    pending_fields: Option<HashMap<String, String>>,
) -> CmdResult<()> {
    match choice {
        ConflictChoice::Cancel => Ok(()),
        ConflictChoice::KeepPlatform => {
            // 强制写回（跳过冲突检查）
            let fields = pending_fields.ok_or_else(|| AppError("缺少待写字段".into()))?;
            super::writer::write_fields(db, vault, rel, &fields, true)?;
            Ok(())
        }
        ConflictChoice::KeepVault => {
            // 以 vault 为准：重读文件并更新 NoteLink.hash
            let full = resolve_in_vault(vault, rel)?;
            let text = std::fs::read_to_string(&full)?;
            let hash = sha256_hex(text.as_bytes());
            let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
            conn.execute(
                "UPDATE NoteLink SET hash = ?2, updated_at = ?3 WHERE vault_rel_path = ?1",
                params![rel, hash, now_iso()],
            )?;
            drop(conn);
            // 顺带重扫单文件，保证关联字段与 vault 一致
            let _ = scanner::scan(db, vault, None);
            Ok(())
        }
    }
}
