//! vault 写回：先读后写 → hash 校验 → 原子替换 → .bak 备份。
//! hash 不一致时返回冲突，绝不静默覆盖。

use super::frontmatter::FrontmatterDoc;
use super::{resolve_in_vault, sha256_hex};
use crate::db::{now_iso, AppError, CmdResult, Db};
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WriteResult {
    Ok,
    Conflict { rel_path: String },
}

/// 读取当前文件 hash 并与 NoteLink 比对。
pub fn check_conflict(db: &Db, vault: &Path, rel: &str) -> CmdResult<Option<String>> {
    let full = resolve_in_vault(vault, rel)?;
    if !full.exists() {
        return Ok(None); // 文件不存在：可新建，无冲突
    }
    let text = std::fs::read_to_string(&full)?;
    let current = sha256_hex(text.as_bytes());
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let stored: Option<String> = conn
        .query_row(
            "SELECT hash FROM NoteLink WHERE vault_rel_path = ?1",
            params![rel],
            |r| r.get(0),
        )
        .ok();
    match stored {
        Some(h) if h != current => Ok(Some(rel.to_string())), // vault 被外部修改
        _ => Ok(None),
    }
}

/// frontmatter 字段契约 v1：逻辑名 → pg_ 命名空间。
/// 旧键（skill / path / level）在文件里已存在时一并更新，保留一轮兼容。
fn contract_key(key: &str) -> &str {
    match key {
        "id" => "pg_id",
        "skill" => "pg_skill",
        "path" => "pg_path",
        "level" => "pg_level",
        "updated_at" => "pg_updated_at",
        other => other,
    }
}

/// 写入 frontmatter 字段（fields 中的键值写入 pg 命名空间层），自动维护 updated_at。
/// force=false 时先做冲突检查。
pub fn write_fields(
    db: &Db,
    vault: &Path,
    rel: &str,
    fields: &HashMap<String, String>,
    force: bool,
) -> CmdResult<WriteResult> {
    if !force {
        if let Some(rel) = check_conflict(db, vault, rel)? {
            return Ok(WriteResult::Conflict { rel_path: rel });
        }
    }
    let full = resolve_in_vault(vault, rel)?;
    let original = if full.exists() {
        std::fs::read_to_string(&full)?
    } else {
        String::new()
    };
    let mut doc = FrontmatterDoc::parse(&original);
    doc.set("pg_schema", Some("1"));
    for (k, v) in fields {
        let mapped = contract_key(k);
        doc.set(mapped, Some(v));
        if mapped != k.as_str() && doc.get(k).is_some() {
            doc.set(k, Some(v));
        }
    }
    let now = now_iso();
    doc.set("pg_updated_at", Some(&now));
    if doc.get("updated_at").is_some() {
        doc.set("updated_at", Some(&now));
    }
    let new_text = doc.serialize();

    // 写回期间挂起自身监听，避免写一次同步一次
    super::super::commands::vault_watch::ignore_paths(&[
        full.clone(),
        full.with_extension("md.tmp"),
        full.with_extension("md.bak"),
    ]);

    // .bak 备份（仅当原文件存在且有内容）
    if !original.is_empty() {
        let bak = full.with_extension("md.bak");
        std::fs::write(&bak, &original)?;
    }
    // 原子替换：先写 .tmp 再 rename
    let tmp = full.with_extension("md.tmp");
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&tmp, &new_text)?;
    std::fs::rename(&tmp, &full)?;

    // 更新 NoteLink.hash
    let new_hash = sha256_hex(new_text.as_bytes());
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "UPDATE NoteLink SET hash = ?2, updated_at = ?3 WHERE vault_rel_path = ?1",
        params![rel, new_hash, now_iso()],
    )?;
    Ok(WriteResult::Ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use rusqlite::params;
    use std::collections::HashMap;

    #[test]
    fn write_preserves_unknown_fields_and_creates_bak() {
        let dir = std::env::temp_dir().join(format!("shiji-vault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        std::fs::create_dir_all(dir.join("db")).unwrap();
        let db = Db::open(dir.join("db")).unwrap();
        let vault = dir.join("vault");
        let rel = "统计/贝叶斯.md";
        let full = vault.join(rel);
        let original = "---\ntitle: 贝叶斯定理\ncustom_field: 保留我\npg_level: 2\n---\n正文内容\n";
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, original).unwrap();

        // 注册 NoteLink，hash 与当前文件一致
        let hash = sha256_hex(original.as_bytes());
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO NoteLink(vault_rel_path, entity_type, entity_id, hash, updated_at) VALUES(?1,'skill',1,?2,?3)",
                params![rel, hash, "2026-12-01T00:00:00"],
            )
            .unwrap();
        }

        let mut fields = HashMap::new();
        fields.insert("pg_level".to_string(), "4".to_string());
        let result = write_fields(&db, &vault, rel, &fields, false).unwrap();
        assert!(matches!(result, WriteResult::Ok));

        let written = std::fs::read_to_string(&full).unwrap();
        assert!(written.contains("pg_level: 4"), "等级已写回");
        assert!(written.contains("custom_field: 保留我"), "未知字段保留");
        assert!(written.contains("正文内容"), "正文不丢失");
        assert!(written.contains("updated_at:"), "时间戳已更新");
        assert!(vault.join("统计/贝叶斯.md.bak").exists(), "生成 .bak 备份");
        assert_eq!(
            std::fs::read_to_string(vault.join("统计/贝叶斯.md.bak")).unwrap(),
            original,
            "备份为原文"
        );

        // 外部修改后写回 → 冲突，不覆盖
        let modified = original.replace("保留我", "被改过了");
        std::fs::write(&full, &modified).unwrap();
        let mut f2 = HashMap::new();
        f2.insert("pg_level".to_string(), "5".to_string());
        let r2 = write_fields(&db, &vault, rel, &f2, false).unwrap();
        assert!(matches!(r2, WriteResult::Conflict { .. }), "hash 不一致应报冲突");
        assert_eq!(std::fs::read_to_string(&full).unwrap(), modified, "禁止静默覆盖");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
