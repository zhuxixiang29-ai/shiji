//! vault 扫描：遍历 .md 文件，按 frontmatter 的 pg_id/skill/path 建立或更新 NoteLink。
//! 更换 vault 路径后重扫：按 vault_rel_path 匹配，不删除旧关联。

use super::frontmatter::FrontmatterDoc;
use super::{sha256_hex, SETTING_VAULT_PATH};
use crate::db::{now_iso, setting_set, AppError, CmdResult, Db};
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    pub done: usize,
}

/// 扫描整个 vault，返回处理的 markdown 文件数；每处理一个文件发一次进度事件。
pub fn scan(db: &Db, vault: &std::path::Path, app: Option<&AppHandle>) -> CmdResult<usize> {
    let mut count = 0usize;
    for entry in WalkDir::new(vault).follow_links(false) {
        let entry = entry.map_err(|e| AppError(format!("扫描失败: {e}")))?;
        let path = entry.path();
        if !entry.file_type().is_file() {
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        // 跳过备份与临时文件
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.ends_with(".bak") || name.ends_with(".tmp") {
            continue;
        }
        let rel = match path.strip_prefix(vault) {
            Ok(r) => r.to_string_lossy().to_string(),
            Err(_) => continue,
        };
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        let hash = sha256_hex(text.as_bytes());
        let doc = FrontmatterDoc::parse(&text);
        upsert_note_link(db, &rel, &hash, &doc)?;
        count += 1;
        if let Some(a) = app {
            let _ = a.emit("vault://scan", ScanProgress { done: count });
        }
    }
    // 记录最近扫描时间
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        setting_set(&conn, "vault_last_scan", &now_iso())?;
        let _ = SETTING_VAULT_PATH; // 保持常量的模块级使用
    }
    Ok(count)
}

/// 依据 frontmatter 内容建立/更新 NoteLink。
/// 字段契约 v1：优先 pg_skill / pg_path，回退旧键 skill / path；实体 id 优先 pg_id。
fn upsert_note_link(
    db: &Db,
    rel: &str,
    hash: &str,
    doc: &FrontmatterDoc,
) -> CmdResult<()> {
    let pg_id = doc.get("pg_id").map(|v| parse_id(&v));
    let skill = doc.get("pg_skill").or_else(|| doc.get("skill"));
    let path = doc.get("pg_path").or_else(|| doc.get("path"));
    let (entity_type, entity_id): (String, i64) = if let Some(v) = skill {
        ("skill".into(), pg_id.filter(|n| *n > 0).unwrap_or_else(|| parse_id(&v)))
    } else if let Some(v) = path {
        ("path".into(), pg_id.filter(|n| *n > 0).unwrap_or_else(|| parse_id(&v)))
    } else if let Some(id) = pg_id {
        ("note".into(), id)
    } else {
        return Ok(()); // 无 pg 命名空间字段的普通笔记，不建立关联
    };
    if entity_id <= 0 {
        return Ok(());
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "INSERT INTO NoteLink(vault_rel_path, entity_type, entity_id, hash, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(vault_rel_path) DO UPDATE SET
           entity_type = excluded.entity_type,
           entity_id = excluded.entity_id,
           hash = excluded.hash,
           updated_at = excluded.updated_at",
        params![rel, entity_type, entity_id, hash, now_iso()],
    )?;
    Ok(())
}

fn parse_id(v: &str) -> i64 {
    v.trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .parse()
        .unwrap_or(0)
}
