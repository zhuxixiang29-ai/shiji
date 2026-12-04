//! vault 扫描：遍历 .md 文件，按 frontmatter 的 pg_id/skill/path 建立或更新 NoteLink。
//! 更换 vault 路径后重扫：按 vault_rel_path 匹配，不删除旧关联。

use super::frontmatter::FrontmatterDoc;
use super::{sha256_hex, SETTING_VAULT_PATH};
use crate::db::{now_iso, setting_set, AppError, CmdResult, Db};
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

/// 这些目录里不会有真笔记，扫进来只会污染列表。
const SKIP_DIRS: &[&str] = &[".obsidian", ".trash", ".git", ".svn", ".stversions"];

#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    pub done: usize,
}

/// 扫描整个 vault，返回处理的 markdown 文件数；每处理一个文件发一次进度事件。
/// 每篇笔记都会进 Note 索引（不依赖 frontmatter），frontmatter 只决定要不要额外建实体关联。
pub fn scan(db: &Db, vault: &std::path::Path, app: Option<&AppHandle>) -> CmdResult<usize> {
    let mut count = 0usize;
    let mut seen: Vec<String> = Vec::new();
    // 只跳过编辑器/版本控制的缓存目录；用户自己的隐藏目录（如 .workbuddy）照常索引
    let walker = WalkDir::new(vault)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if !e.file_type().is_dir() || e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !SKIP_DIRS.iter().any(|d| name == *d)
        });
    for entry in walker {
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
        upsert_note(db, &rel, &hash, &doc)?;
        upsert_note_link(db, &rel, &hash, &doc)?;
        seen.push(rel);
        count += 1;
        if let Some(a) = app {
            let _ = a.emit("vault://scan", ScanProgress { done: count });
        }
    }
    prune_missing(db, &seen)?;
    // 记录最近扫描时间
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        setting_set(&conn, "vault_last_scan", &now_iso())?;
        let _ = SETTING_VAULT_PATH; // 保持常量的模块级使用
    }
    Ok(count)
}

/// 单篇索引：导入流程用它把刚写进 vault 的文件立刻登记，不必跑全量扫描。
pub fn index_one(db: &Db, vault: &std::path::Path, rel: &str) -> CmdResult<String> {
    let full = super::resolve_in_vault(vault, rel)?;
    let bytes = std::fs::read(&full).map_err(|e| AppError(format!("读取笔记失败: {e}")))?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    let hash = sha256_hex(text.as_bytes());
    let doc = FrontmatterDoc::parse(&text);
    upsert_note(db, rel, &hash, &doc)?;
    upsert_note_link(db, rel, &hash, &doc)?;
    Ok(note_title(&doc, rel))
}

/// 标题优先级：frontmatter title > 正文首个 H1 > 文件名。
pub fn note_title(doc: &FrontmatterDoc, rel: &str) -> String {
    if let Some(t) = doc.get("title") {
        if !t.trim().is_empty() {
            return t.trim().to_string();
        }
    }
    let mut fenced = false;
    for line in doc.body.lines() {
        let l = line.trim_start();
        if l.starts_with("```") || l.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(rest) = l.strip_prefix("# ") {
            let t = rest.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    std::path::Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(rel)
        .to_string()
}

fn upsert_note(db: &Db, rel: &str, hash: &str, doc: &FrontmatterDoc) -> CmdResult<()> {
    let title = note_title(doc, rel);
    let dir = std::path::Path::new(rel)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let chars = doc.body.chars().count() as i64;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "INSERT INTO Note(rel_path, title, dir, chars, hash, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(rel_path) DO UPDATE SET
           title = excluded.title,
           dir = excluded.dir,
           chars = excluded.chars,
           hash = excluded.hash,
           updated_at = excluded.updated_at",
        params![rel, title, dir, chars, hash, now_iso()],
    )?;
    Ok(())
}

/// 清掉磁盘上已不存在的笔记行，避免列表里留下幽灵条目。
fn prune_missing(db: &Db, seen: &[String]) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare("SELECT rel_path FROM Note")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut gone: Vec<String> = Vec::new();
    for row in rows {
        let rel = row?;
        if !seen.iter().any(|s| s == &rel) {
            gone.push(rel);
        }
    }
    for rel in gone {
        conn.execute("DELETE FROM Note WHERE rel_path = ?1", params![rel])?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_vault(tag: &str) -> (std::path::PathBuf, Db) {
        let dir = std::env::temp_dir().join(format!("shiji-scan-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("保险学")).unwrap();
        let db = Db::open(dir.join("db")).unwrap();
        (dir, db)
    }

    fn write(dir: &std::path::Path, rel: &str, text: &str) {
        let full = dir.join(rel);
        if let Some(p) = full.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(full, text).unwrap();
    }

    fn titles(db: &Db) -> Vec<String> {
        let conn = db.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT title FROM Note ORDER BY title").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn indexes_notes_without_frontmatter() {
        let (dir, db) = temp_vault("plain");
        write(&dir, "有头.md", "---\ntitle: 带标题的笔记\n---\n正文\n");
        write(&dir, "保险学/只有H1.md", "# 报行合一\n\n正文\n");
        write(&dir, "保险学/什么都没有.md", "直接是正文，没有标题。\n");
        let n = scan(&db, &dir, None).unwrap();
        assert_eq!(n, 3);
        let t = titles(&db);
        // frontmatter 标题 > 首个 H1 > 文件名
        assert_eq!(t.len(), 3);
        for want in ["报行合一", "带标题的笔记", "什么都没有"] {
            assert!(t.iter().any(|x| x == want), "缺少标题：{want}（实际 {t:?}）");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rescan_prunes_removed_files() {
        let (dir, db) = temp_vault("prune");
        write(&dir, "a.md", "# 甲\n");
        write(&dir, "b.md", "# 乙\n");
        scan(&db, &dir, None).unwrap();
        assert_eq!(titles(&db).len(), 2);
        std::fs::remove_file(dir.join("b.md")).unwrap();
        scan(&db, &dir, None).unwrap();
        assert_eq!(titles(&db), vec!["甲"], "磁盘上已删除的笔记应从索引里清掉");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_editor_cache_dirs_but_keeps_user_hidden_notes() {
        let (dir, db) = temp_vault("skip");
        write(&dir, ".trash/删掉的.md", "# 不该被索引\n");
        write(&dir, ".obsidian/缓存.md", "# 也不该\n");
        write(&dir, ".workbuddy/自己的笔记.md", "# 该被索引\n");
        write(&dir, "正常.md", "# 正常\n");
        scan(&db, &dir, None).unwrap();
        let t = titles(&db);
        assert_eq!(t.len(), 2, "实际：{t:?}");
        assert!(t.iter().any(|x| x == "该被索引"));
        assert!(t.iter().any(|x| x == "正常"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn h1_inside_code_fence_is_not_a_title() {
        let (dir, db) = temp_vault("fence");
        write(&dir, "code.md", "```\n# 这不是标题\n```\n正文\n");
        scan(&db, &dir, None).unwrap();
        assert_eq!(titles(&db), vec!["code"], "代码块里的 # 不算标题，应回退文件名");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
