//! 笔记库读取：列表（供「笔记」页浏览与搜索）与正文（阅读用，不截断到 AI 的 4000 字）。
//! 正文始终留在 vault，数据库只存索引；所有路径都以 vault 相对路径为准。

use crate::db::{AppError, CmdResult, Db};
use crate::vault::frontmatter::FrontmatterDoc;
use crate::vault::{self, scanner};
use rusqlite::params;
use serde::Serialize;
use std::path::Path;
use tauri::State;

/// 阅读时允许的正文字数上限：再长就只给前面一段，避免一次把几十万字塞进 webview。
const BODY_MAX_CHARS: usize = 200_000;

#[derive(Debug, Serialize, Clone)]
pub struct NoteRow {
    pub rel_path: String,
    pub title: String,
    pub dir: String,
    pub chars: i64,
    pub updated_at: String,
    /// 该笔记挂到的实体（技能/路径/复习卡），没有则为空
    pub entity_type: Option<String>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct NoteDetail {
    pub rel_path: String,
    pub title: String,
    pub dir: String,
    pub body: String,
    pub chars: usize,
    pub truncated: bool,
    pub updated_at: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct NoteStats {
    pub total: i64,
    pub linked: i64,
    pub dirs: i64,
    pub last_scan: Option<String>,
    pub vault_path: Option<String>,
}

/// 笔记列表：`query` 为空时返回全部，按目录 + 标题排序；
/// `dir` 传了就只看该目录（前端分组点击时用）。
#[tauri::command]
pub fn note_list(
    db: State<Db>,
    query: Option<String>,
    dir: Option<String>,
) -> CmdResult<Vec<NoteRow>> {
    let q = query.unwrap_or_default();
    let d = dir.unwrap_or_default();
    let like = format!("%{}%", q.trim());
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT n.rel_path, n.title, n.dir, n.chars, n.updated_at, l.entity_type, l.entity_id
         FROM Note n
         LEFT JOIN NoteLink l ON l.vault_rel_path = n.rel_path
         WHERE (?1 = '' OR n.title LIKE ?2 OR n.rel_path LIKE ?2)
           AND (?3 = '' OR n.dir = ?3)
         ORDER BY n.dir, n.title",
    )?;
    let rows = stmt.query_map(params![q.trim(), like, d], |r| {
        Ok(NoteRow {
            rel_path: r.get(0)?,
            title: r.get(1)?,
            dir: r.get(2)?,
            chars: r.get(3)?,
            updated_at: r.get(4)?,
            entity_type: r.get(5)?,
            entity_id: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 笔记概览：总数、已关联数、目录数、上次扫描时间，用于空态与页头。
#[tauri::command]
pub fn note_stats(db: State<Db>) -> CmdResult<NoteStats> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM Note", [], |r| r.get(0))?;
    let linked: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Note n JOIN NoteLink l ON l.vault_rel_path = n.rel_path",
        [],
        |r| r.get(0),
    )?;
    let dirs: i64 =
        conn.query_row("SELECT COUNT(DISTINCT dir) FROM Note", [], |r| r.get(0))?;
    let last_scan = crate::db::setting_get(&conn, "vault_last_scan")?;
    let vault_path = crate::db::setting_get(&conn, vault::SETTING_VAULT_PATH)?;
    Ok(NoteStats {
        total,
        linked,
        dirs,
        last_scan,
        vault_path,
    })
}

/// 读正文：完整返回（上限 20 万字），不走 AI 用的 4000 字截断。
#[tauri::command]
pub fn note_body(db: State<Db>, rel_path: String) -> CmdResult<NoteDetail> {
    let vault_path = vault::vault_path_from_settings(&db)?;
    let full = vault::resolve_in_vault(&vault_path, &rel_path)?;
    let meta = std::fs::metadata(&full).map_err(|_| AppError("笔记不存在或已被移动".into()))?;
    if !meta.is_file() {
        return Err(AppError("这不是一篇笔记文件".into()));
    }
    let raw = std::fs::read(&full).map_err(|e| AppError(format!("读取失败: {e}")))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let doc = FrontmatterDoc::parse(&text);
    let title = scanner::note_title(&doc, &rel_path);
    let chars = doc.body.chars().count();
    let truncated = chars > BODY_MAX_CHARS;
    let body = if truncated {
        doc.body.chars().take(BODY_MAX_CHARS).collect()
    } else {
        doc.body.clone()
    };
    let dir = Path::new(&rel_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let link: Option<(String, i64)> = conn
        .query_row(
            "SELECT entity_type, entity_id FROM NoteLink WHERE vault_rel_path = ?1",
            params![rel_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let updated_at: String = conn
        .query_row(
            "SELECT updated_at FROM Note WHERE rel_path = ?1",
            params![rel_path],
            |r| r.get(0),
        )
        .unwrap_or_default();
    Ok(NoteDetail {
        rel_path,
        title,
        dir,
        body,
        chars,
        truncated,
        updated_at,
        entity_type: link.as_ref().map(|(t, _)| t.clone()),
        entity_id: link.map(|(_, id)| id),
    })
}

/// 单篇重新索引：文件在外部被改过（或导入后立刻登记）时用。
#[tauri::command]
pub fn note_reindex(db: State<Db>, rel_path: String) -> CmdResult<String> {
    let vault_path = vault::vault_path_from_settings(&db)?;
    scanner::index_one(&db, &vault_path, &rel_path)
}
