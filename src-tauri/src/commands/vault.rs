use crate::db::{off_main, AppError, CmdResult, Db};
use crate::vault::{self, conflict, scanner, writer, VaultStatus};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::FsExt;

#[tauri::command]
pub fn vault_status(db: State<Db>) -> CmdResult<VaultStatus> {
    Ok(vault::current_status(&db))
}

/// 选择 vault 目录：只允许目录选择框，保存前校验可读。
///
/// 对话框必须用非阻塞的 `pick_folder`：同步命令跑在主线程，
/// 一旦用 `blocking_pick_folder` 就会等待一个「只能在主线程显示」的面板，直接死锁。
#[tauri::command]
pub async fn vault_pick(app: AppHandle, db: State<'_, Db>) -> CmdResult<VaultStatus> {
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    app.dialog().file().pick_folder(move |picked| {
        // 面板关掉时容量为 1 的通道不会满，这里不会阻塞
        let _ = tx.blocking_send(picked);
    });
    let picked = match rx.recv().await.flatten() {
        Some(p) => p,
        None => return Ok(vault::current_status(db.inner())), // 用户取消：保持原状态
    };

    let path = picked.to_string();
    let pb = std::path::PathBuf::from(&path);
    if !vault::readable_dir(&pb) {
        return Ok(VaultStatus::Error {
            path: Some(path),
            message: "目录不可读".into(),
        });
    }
    // 运行时授权：fs scope 只放开用户所选的笔记目录
    let _ = app.fs_scope().allow_directory(&pb, true);
    vault::save_vault_path(db.inner(), &path)?;

    // 换目录后自动重扫；几千篇笔记可能要几秒，放到后台线程，界面照常响应
    let handle = app.clone();
    let scan_root = pb.clone();
    let app_for_scan = handle.clone();
    off_main(move || {
        let db = app_for_scan.state::<Db>();
        // NoteLink 按 rel_path 匹配，不丢旧关联
        scanner::scan(&db, &scan_root, Some(&app_for_scan))?;
        Ok(())
    })
    .await?;

    // 监听跟随新目录（原本没监听就不擅自打开）
    if crate::commands::vault_watch::status().watching {
        if let Err(e) = crate::commands::vault_watch::start(&handle, &handle.state::<Db>()) {
            eprintln!("切换目录后重启监听失败：{e}");
        }
    }
    Ok(VaultStatus::Connected { path })
}

/// 全量扫描 vault，返回处理的 markdown 文件数。
#[tauri::command]
pub async fn vault_scan(app: AppHandle) -> CmdResult<usize> {
    off_main(move || {
        let db = app.state::<Db>();
        let vault = vault::vault_path_from_settings(&db)?;
        scanner::scan(&db, &vault, Some(&app))
    })
    .await
}

#[derive(Debug, Serialize)]
pub struct RescanOutcome {
    pub scanned: usize,
    pub links: i64,
    pub watching: bool,
    pub path: String,
}

/// 重扫：全量扫描 + 关联数量统计；若正在监听则把监听切到当前目录。
#[tauri::command]
pub async fn vault_rescan(app: AppHandle) -> CmdResult<RescanOutcome> {
    let scan_app = app.clone();
    let (scanned, links, path) = off_main(move || {
        let db = scan_app.state::<Db>();
        let vault = vault::vault_path_from_settings(&db)?;
        let scanned = scanner::scan(&db, &vault, Some(&scan_app))?;
        let links: i64 = {
            let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
            conn.query_row("SELECT COUNT(*) FROM NoteLink", [], |r| r.get(0))?
        };
        Ok((scanned, links, vault.to_string_lossy().to_string()))
    })
    .await?;

    let watching_before = crate::commands::vault_watch::status().watching;
    if watching_before {
        // 目录可能已更换：重启监听以跟随新根路径
        let db = app.state::<Db>();
        crate::commands::vault_watch::start(&app, &db)?;
    }
    Ok(RescanOutcome {
        scanned,
        links,
        watching: crate::commands::vault_watch::status().watching,
        path,
    })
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

/// 交给 AI 的单篇上限：超过就截断并在前端提示，避免一次发太多字。
const NOTE_MAX_CHARS: usize = 4000;
const NOTE_MAX_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct NoteContent {
    pub rel_path: String,
    pub title: String,
    pub text: String,
    pub chars: usize,
    pub truncated: bool,
}

/// 去掉开头的 frontmatter，只留正文；标题优先取 frontmatter 的 title。
fn strip_frontmatter(text: &str) -> (&str, Option<String>) {
    let mut lines = text.lines();
    if lines.next().map(|l| l.trim_end()) != Some("---") {
        return (text, None);
    }
    let mut title = None;
    let mut consumed = 0usize;
    for line in text.lines().skip(1) {
        consumed += line.len() + 1;
        if line.trim_end() == "---" {
            let head = &text[..consumed.min(text.len())];
            for l in head.lines() {
                if let Some(v) = l.strip_prefix("title:") {
                    let v = v.trim().trim_matches('"').trim_matches('\'').trim();
                    if !v.is_empty() {
                        title = Some(v.to_string());
                    }
                }
            }
            return (&text[consumed.min(text.len())..], title);
        }
    }
    (text, None) // 没有闭合的 frontmatter，按纯正文处理
}

/// 读一篇笔记的正文：只允许 vault 内的相对路径，按 4000 字截断。
/// 供 AI 出题与问答引用；不写库、不改文件。
#[tauri::command]
pub fn note_read(db: State<Db>, rel_path: String) -> CmdResult<NoteContent> {
    let vault = vault::vault_path_from_settings(&db)?;
    let full = vault::resolve_in_vault(&vault, &rel_path)?;
    let meta = std::fs::metadata(&full).map_err(|_| AppError("笔记不存在或已被移动".into()))?;
    if !meta.is_file() {
        return Err(AppError("这不是一篇笔记文件".into()));
    }
    if meta.len() > NOTE_MAX_BYTES {
        return Err(AppError("笔记超过 1MB，先精简后再交给 AI".into()));
    }
    let raw = std::fs::read(&full)?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (body, fm_title) = strip_frontmatter(&text);
    let body = body.trim();

    let title = fm_title.unwrap_or_else(|| {
        std::path::Path::new(&rel_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&rel_path)
            .to_string()
    });

    let chars = body.chars().count();
    let truncated = chars > NOTE_MAX_CHARS;
    let out = if truncated {
        body.chars().take(NOTE_MAX_CHARS).collect::<String>()
    } else {
        body.to_string()
    };

    Ok(NoteContent {
        rel_path,
        title,
        text: out,
        chars,
        truncated,
    })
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
