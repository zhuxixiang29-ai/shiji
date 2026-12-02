pub mod conflict;
pub mod frontmatter;
pub mod scanner;
pub mod writer;

use crate::db::{setting_get, setting_set, AppError, CmdResult, Db};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const SETTING_VAULT_PATH: &str = "vault_path";

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum VaultStatus {
    Disconnected,
    Connected {
        path: String,
    },
    /// 前端在扫描期间本地维护该状态；Rust 侧仅用于类型完整性
    #[allow(dead_code)]
    Scanning {
        path: String,
    },
    Error {
        path: Option<String>,
        message: String,
    },
}

/// 从 Setting 表读取 vault 路径并校验可读；失效时返回 error 状态（其他页面据此静默降级）。
pub fn current_status(db: &Db) -> VaultStatus {
    let conn = match db.0.lock() {
        Ok(c) => c,
        Err(e) => {
            return VaultStatus::Error {
                path: None,
                message: e.to_string(),
            }
        }
    };
    match setting_get(&conn, SETTING_VAULT_PATH) {
        Ok(Some(p)) => {
            let pb = PathBuf::from(&p);
            if readable_dir(&pb) {
                VaultStatus::Connected { path: p }
            } else {
                VaultStatus::Error {
                    path: Some(p),
                    message: "目录不可读或已被移动，请重新选择".into(),
                }
            }
        }
        _ => VaultStatus::Disconnected,
    }
}

pub fn readable_dir(p: &Path) -> bool {
    p.is_dir() && std::fs::read_dir(p).is_ok()
}

/// 解析并校验 vault 内相对路径，拒绝越界（.. 逃逸）。
pub fn resolve_in_vault(vault: &Path, rel: &str) -> CmdResult<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(AppError("非法的相对路径".into()));
    }
    Ok(vault.join(rel_path))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

pub fn vault_path_from_settings(db: &Db) -> CmdResult<PathBuf> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    match setting_get(&conn, SETTING_VAULT_PATH)? {
        Some(p) => {
            let pb = PathBuf::from(&p);
            if readable_dir(&pb) {
                Ok(pb)
            } else {
                Err(AppError("笔记目录不可读或已被移动".into()))
            }
        }
        None => Err(AppError("尚未配置笔记目录".into())),
    }
}

pub fn save_vault_path(db: &Db, path: &str) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    setting_set(&conn, SETTING_VAULT_PATH, path)
}
