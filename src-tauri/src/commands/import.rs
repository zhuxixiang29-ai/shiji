//! 文件导入：Markdown（frontmatter → 实体 + NoteLink）与 JSON（结构化实体）。
//! 每个文件一个事务：任一实体写库失败则该文件整体回滚，不留半写入。

use crate::db::{now_iso, today, AppError, CmdResult, Db};
use crate::vault::frontmatter::FrontmatterDoc;
use crate::vault::{self, scanner, sha256_hex};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_fs::FsExt;

/// 协作式取消标志：由 import_cancel 置位，导入各阶段检查后回滚当前文件事务。
static IMPORT_CANCELLED: AtomicBool = AtomicBool::new(false);

fn is_cancelled() -> bool {
    IMPORT_CANCELLED.load(Ordering::SeqCst)
}

#[derive(Debug, Serialize)]
pub struct ImportResult {
    pub file: String,
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    /// 不算错误、但用户需要知道的事（复制到了哪里、为什么没入库）
    pub hints: Vec<String>,
    /// Markdown 入库后的 vault 相对路径
    pub note_path: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ImportProgress {
    pub file: String,
    pub stage: String, // 读取 / 解析 / 校验 / 写库 / 关联
}

#[derive(Debug, Serialize)]
pub struct ImportRecordRow {
    pub id: i64,
    pub file: String,
    pub at: String,
    pub count: i64,
    pub errors: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct JsonBundle {
    skills: Option<Vec<JsonSkill>>,
    paths: Option<Vec<JsonPath>>,
    review_cards: Option<Vec<JsonReviewCard>>,
    /// Markdown 导入时记录来源笔记相对路径，用于建立 NoteLink 指针。
    #[serde(default)]
    note_rel_path: Option<String>,
    /// 来源文件内容 hash，供 Obsidian 同步做冲突检测。
    #[serde(default)]
    note_hash: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JsonSkill {
    name: String,
    parent: Option<String>,
    level: Option<i64>,
    radar_group: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JsonPath {
    title: String,
    #[serde(rename = "type")]
    path_type: Option<String>,
    status: Option<String>,
    target_date: Option<String>,
    milestones: Option<Vec<JsonMilestone>>,
}

#[derive(Debug, Deserialize)]
struct JsonMilestone {
    title: String,
    due_date: Option<String>,
    next_action: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JsonReviewCard {
    source_type: Option<String>,
    source_ref: String,
    due_date: Option<String>,
}

fn emit(app: &AppHandle, file: &str, stage: &str) {
    let _ = app.emit(
        "import://progress",
        ImportProgress {
            file: file.to_string(),
            stage: stage.to_string(),
        },
    );
}

/// 请求取消当前导入：不强制中断线程，导入器在阶段边界与实体循环内检查并回滚。
#[tauri::command]
pub fn import_cancel() {
    IMPORT_CANCELLED.store(true, Ordering::SeqCst);
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_string()
}

fn cancelled_result(file: &str) -> ImportResult {
    ImportResult {
        file: file.to_string(),
        imported: 0,
        skipped: 0,
        errors: vec!["导入已取消".into()],
        hints: vec![],
        note_path: None,
    }
}

/// 导入若干文件。解析 + hash 校验 + 写库都不轻，必须离开主线程：
/// 同步命令在主线程跑，选的笔记一多，进度事件发不出去、窗口会看起来卡死。
#[tauri::command]
pub async fn import_files(app: AppHandle, paths: Vec<String>) -> CmdResult<Vec<ImportResult>> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = {
            use tauri::Manager;
            handle.state::<Db>()
        };
        import_files_blocking(&handle, &db, &paths)
    })
    .await
    .map_err(|e| AppError(format!("导入线程异常：{e}")))?
}

fn import_files_blocking(
    app: &AppHandle,
    db: &Db,
    paths: &[String],
) -> CmdResult<Vec<ImportResult>> {
    IMPORT_CANCELLED.store(false, Ordering::SeqCst);
    let mut results = Vec::with_capacity(paths.len());
    for p in paths {
        if is_cancelled() {
            results.push(cancelled_result(&file_name(p)));
            break;
        }
        // 运行时授权：fs scope 只放开本次选择的文件（导入目录）
        if let Ok(file_path) = std::fs::canonicalize(p) {
            if let Some(dir) = file_path.parent() {
                let _ = app.fs_scope().allow_directory(dir, false);
            }
        }
        let result = import_one(app, db, p);
        let stopped = is_cancelled();
        results.push(result);
        if stopped {
            break;
        }
    }
    Ok(results)
}

fn import_one(app: &AppHandle, db: &Db, path: &str) -> ImportResult {
    let file = file_name(path);
    let mut result = ImportResult {
        file: file.clone(),
        imported: 0,
        skipped: 0,
        errors: vec![],
        hints: vec![],
        note_path: None,
    };

    emit(app, &file, "读取");
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            result.errors.push(format!("读取失败: {e}"));
            record_import(db, &file, &result);
            return result;
        }
    };
    if is_cancelled() {
        return cancelled_result(&file);
    }

    emit(app, &file, "解析");
    if path.to_ascii_lowercase().ends_with(".json") {
        return import_json(app, db, &file, &text, result);
    }
    import_markdown(app, db, path, &file, &text, result)
}

/// Markdown：正文必须进笔记库（Note 索引），frontmatter 只决定要不要额外建实体。
/// 文件不在笔记库内时复制进 `导入/`，避免索引指向一个随时会被移动的库外路径。
fn import_markdown(
    app: &AppHandle,
    db: &Db,
    path: &str,
    file: &str,
    text: &str,
    mut result: ImportResult,
) -> ImportResult {
    let vault = match vault::vault_path_from_settings(db) {
        Ok(v) => v,
        Err(_) => {
            result.hints.push(format!(
                "「{file}」没有入库：还没有连接笔记库。到设置 → Obsidian 笔记库选择一个目录后再导入；Markdown 的正文不会复制进数据库，只留在笔记库里。"
            ));
            record_import(db, file, &result);
            return result;
        }
    };

    // 1) 定位到库内相对路径：已在库内直接用，库外则复制进「导入/」
    let (rel, copied) = match rel_in_vault(&vault, path) {
        Some(rel) => (rel, false),
        None => match copy_into_vault(&vault, path, file) {
            Ok(pair) => pair,
            Err(e) => {
                result.errors.push(format!("复制进笔记库失败: {e}"));
                record_import(db, file, &result);
                return result;
            }
        },
    };

    // 2) 建索引：任何 md 都会出现在「笔记」页，不再要求 frontmatter
    match scanner::index_one(db, &vault, &rel) {
        Ok(title) => {
            result.imported += 1;
            result.note_path = Some(rel.clone());
            result.hints.push(if copied {
                format!("已复制进笔记库：{rel}（标题「{title}」）")
            } else {
                format!("已在笔记库内：{rel}（标题「{title}」，已更新索引）")
            });
        }
        Err(e) => {
            result.errors.push(format!("建立笔记索引失败: {e}"));
            record_import(db, file, &result);
            return result;
        }
    }
    if is_cancelled() {
        return cancelled_result(file);
    }

    // 3) frontmatter 有 skill/path/title 时，额外建实体与关联
    let bundle = markdown_to_bundle(text, &rel, sha256_hex(text.as_bytes()));
    emit(app, file, "校验");
    let mut issues = Vec::new();
    validate_bundle(&bundle, &mut issues);
    if !issues.is_empty() {
        result
            .errors
            .extend(issues.into_iter().map(|e| format!("frontmatter 校验失败: {e}")));
        record_import(db, file, &result);
        return result;
    }
    if is_cancelled() {
        return cancelled_result(file);
    }

    emit(app, file, "写库");
    let tx_outcome: CmdResult<()> = match db.0.lock() {
        Ok(conn) => {
            let mut conn = conn;
            // 先落到变量里再返回，让事务借用先结束，conn 才能安全释放
            let outcome = match conn.transaction() {
                Ok(tx) => match write_bundle(&tx, &bundle, &mut result) {
                    Ok(()) => tx.commit().map_err(|e| AppError(format!("提交失败: {e}"))),
                    Err(e) => {
                        let _ = tx.rollback();
                        Err(e)
                    }
                },
                Err(e) => Err(AppError(e.to_string())),
            };
            outcome
        }
        Err(e) => Err(AppError(e.to_string())),
    };
    if let Err(e) = tx_outcome {
        // 笔记本身已入库，只是实体关联没写进去，不要谎报成整体失败
        result
            .errors
            .push(format!("frontmatter 实体未写入（已回滚，笔记本身已入库）: {e}"));
    }

    emit(app, file, "关联");
    record_import(db, file, &result);
    result
}

/// JSON 初始化包：技能 / 路径 / 复习卡，与笔记库无关。
fn import_json(
    app: &AppHandle,
    db: &Db,
    file: &str,
    text: &str,
    mut result: ImportResult,
) -> ImportResult {
    let bundle = match serde_json::from_str::<JsonBundle>(text) {
        Ok(b) => b,
        Err(e) => {
            result.errors.push(format!("解析失败: {e}"));
            record_import(db, file, &result);
            return result;
        }
    };
    if is_cancelled() {
        return cancelled_result(file);
    }

    emit(app, file, "校验");
    let mut issues = Vec::new();
    validate_bundle(&bundle, &mut issues);
    if !issues.is_empty() {
        result.errors.extend(issues.into_iter().map(|e| format!("校验失败: {e}")));
        record_import(db, file, &result);
        return result;
    }
    if is_cancelled() {
        return cancelled_result(file);
    }

    emit(app, file, "写库");
    let tx_outcome: CmdResult<()> = match db.0.lock() {
        Ok(conn) => {
            let mut conn = conn;
            let outcome = match conn.transaction() {
                Ok(tx) => match write_bundle(&tx, &bundle, &mut result) {
                    Ok(()) => tx.commit().map_err(|e| AppError(format!("提交失败: {e}"))),
                    Err(e) => {
                        let _ = tx.rollback();
                        if is_cancelled() {
                            Err(AppError("导入已取消".into()))
                        } else {
                            Err(e)
                        }
                    }
                },
                Err(e) => Err(AppError(e.to_string())),
            };
            outcome
        }
        Err(e) => Err(AppError(e.to_string())),
    };
    if let Err(e) = tx_outcome {
        result.imported = 0;
        result.errors.push(format!("写库失败（已回滚）: {e}"));
        record_import(db, file, &result);
        return result;
    }

    emit(app, file, "关联");
    record_import(db, file, &result);
    result
}

/// 文件是否已在笔记库内；是则返回 vault 相对路径。
fn rel_in_vault(vault: &Path, path: &str) -> Option<String> {
    let v = std::fs::canonicalize(vault).ok()?;
    let p = std::fs::canonicalize(path).ok()?;
    p.strip_prefix(&v)
        .ok()
        .map(|r| r.to_string_lossy().to_string())
}

/// 把库外文件复制进 `导入/`：同名但内容不同则加序号，内容相同直接复用。
/// 返回 (相对路径, 是否新建)。
fn copy_into_vault(vault: &Path, src: &str, file: &str) -> CmdResult<(String, bool)> {
    let dir = vault.join("导入");
    std::fs::create_dir_all(&dir).map_err(|e| AppError(format!("创建导入目录失败: {e}")))?;
    let bytes = std::fs::read(src).map_err(|e| AppError(format!("读取源文件失败: {e}")))?;
    let src_hash = sha256_hex(&bytes);
    let stem = Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("未命名");
    for i in 1..=99 {
        let name = if i == 1 {
            format!("{stem}.md")
        } else {
            format!("{stem}-{i}.md")
        };
        let rel = format!("导入/{name}");
        let dest = vault.join(&rel);
        if dest.exists() {
            if let Ok(existing) = std::fs::read(&dest) {
                if sha256_hex(&existing) == src_hash {
                    return Ok((rel, false));
                }
            }
            continue;
        }
        std::fs::write(&dest, &bytes).map_err(|e| AppError(format!("写入失败: {e}")))?;
        return Ok((rel, true));
    }
    Err(AppError("导入目录里同名文件过多，先整理后再试".into()))
}

/// 写库前校验：字段非空、枚举取值合法、等级范围正确。
/// 校验失败不写库，避免无谓的事务回滚。
fn validate_bundle(bundle: &JsonBundle, issues: &mut Vec<String>) {
    if let Some(skills) = &bundle.skills {
        for (i, s) in skills.iter().enumerate() {
            if s.name.trim().is_empty() {
                issues.push(format!("技能 #{i} 名称为空"));
            }
            if let Some(level) = s.level {
                if !(1..=5).contains(&level) {
                    issues.push(format!("技能「{}」等级超出 1-5", s.name));
                }
            }
        }
    }
    if let Some(paths) = &bundle.paths {
        for (i, p) in paths.iter().enumerate() {
            if p.title.trim().is_empty() {
                issues.push(format!("路径 #{i} 标题为空"));
            }
            if let Some(t) = &p.path_type {
                if !matches!(t.as_str(), "course" | "book" | "project") {
                    issues.push(format!("路径「{}」类型非法: {t}", p.title));
                }
            }
            if let Some(s) = &p.status {
                if !matches!(s.as_str(), "active" | "paused" | "done" | "archived") {
                    issues.push(format!("路径「{}」状态非法: {s}", p.title));
                }
            }
            if let Some(ms) = &p.milestones {
                for (j, m) in ms.iter().enumerate() {
                    if m.title.trim().is_empty() {
                        issues.push(format!("路径「{}」里程碑 #{j} 标题为空", p.title));
                    }
                }
            }
        }
    }
    if let Some(cards) = &bundle.review_cards {
        for (i, c) in cards.iter().enumerate() {
            if c.source_ref.trim().is_empty() {
                issues.push(format!("复习卡 #{i} 来源为空"));
            }
        }
    }
}

/// Markdown 导入：frontmatter 的 title/skill/path 字段转成实体 + 一张复习卡 + NoteLink 指针。
fn markdown_to_bundle(text: &str, rel_path: &str, hash: String) -> JsonBundle {
    let doc = FrontmatterDoc::parse(text);
    let title = doc.get("title");
    let skill = doc.get("skill");
    let path = doc.get("path");
    JsonBundle {
        note_rel_path: Some(rel_path.to_string()),
        note_hash: Some(hash),
        skills: skill.map(|name| {
            vec![JsonSkill {
                name,
                parent: None,
                level: None,
                radar_group: None,
            }]
        }),
        paths: path.map(|t| {
            vec![JsonPath {
                title: t,
                path_type: None,
                status: None,
                target_date: None,
                milestones: None,
            }]
        }),
        review_cards: title.map(|t| {
            vec![JsonReviewCard {
                source_type: Some("note".into()),
                source_ref: t,
                due_date: Some(today()),
            }]
        }),
    }
}

fn write_bundle(
    tx: &rusqlite::Transaction,
    bundle: &JsonBundle,
    result: &mut ImportResult,
) -> CmdResult<()> {
    if let Some(skills) = &bundle.skills {
        for s in skills {
            if is_cancelled() {
                return Err(AppError("导入已取消".into()));
            }
            // 同名技能跳过
            let exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM Skill WHERE name = ?1",
                params![s.name],
                |r| r.get(0),
            )?;
            if exists > 0 {
                result.skipped += 1;
                continue;
            }
            let parent_id: Option<i64> = match &s.parent {
                Some(pname) => tx
                    .query_row(
                        "SELECT id FROM Skill WHERE name = ?1",
                        params![pname],
                        |r| r.get(0),
                    )
                    .ok(),
                None => None,
            };
            tx.execute(
                "INSERT INTO Skill(name, parent_id, level, radar_group) VALUES(?1, ?2, ?3, ?4)",
                params![
                    s.name,
                    parent_id,
                    s.level.unwrap_or(1).clamp(1, 5),
                    s.radar_group
                ],
            )?;
            result.imported += 1;
        }
    }
    if let Some(paths) = &bundle.paths {
        for p in paths {
            if is_cancelled() {
                return Err(AppError("导入已取消".into()));
            }
            let exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM Path WHERE title = ?1",
                params![p.title],
                |r| r.get(0),
            )?;
            if exists > 0 {
                result.skipped += 1;
                continue;
            }
            tx.execute(
                "INSERT INTO Path(title, type, status, target_date) VALUES(?1, ?2, ?3, ?4)",
                params![
                    p.title,
                    p.path_type.clone().unwrap_or_else(|| "course".into()),
                    p.status.clone().unwrap_or_else(|| "active".into()),
                    p.target_date
                ],
            )?;
            let path_id = tx.last_insert_rowid();
            result.imported += 1;
            if let Some(ms) = &p.milestones {
                for (i, m) in ms.iter().enumerate() {
                    if is_cancelled() {
                        return Err(AppError("导入已取消".into()));
                    }
                    tx.execute(
                        "INSERT INTO Milestone(path_id, title, ord, due_date, next_action) VALUES(?1, ?2, ?3, ?4, ?5)",
                        params![path_id, m.title, (i + 1) as i64, m.due_date, m.next_action],
                    )?;
                    result.imported += 1;
                }
            }
        }
    }
    if let Some(cards) = &bundle.review_cards {
        for c in cards {
            if is_cancelled() {
                return Err(AppError("导入已取消".into()));
            }
            let exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM ReviewCard WHERE source_ref = ?1 AND deleted_at IS NULL",
                params![c.source_ref],
                |r| r.get(0),
            )?;
            if exists > 0 {
                result.skipped += 1;
                continue;
            }
            tx.execute(
                "INSERT INTO ReviewCard(source_type, source_ref, due_date) VALUES(?1, ?2, ?3)",
                params![
                    c.source_type.clone().unwrap_or_else(|| "note".into()),
                    c.source_ref,
                    c.due_date.clone().unwrap_or_else(today)
                ],
            )?;
            result.imported += 1;
        }
    }

    // Markdown 导入建立 NoteLink 指针：一条笔记对应一个主实体（技能优先，其次路径，最后复习卡）。
    if let (Some(rel), Some(hash)) = (&bundle.note_rel_path, &bundle.note_hash) {
        let mut link: Option<(&str, i64)> = None;
        if let Some(s) = bundle.skills.as_ref().and_then(|v| v.first()) {
            link = tx
                .query_row(
                    "SELECT id FROM Skill WHERE name = ?1",
                    params![s.name],
                    |r| r.get(0),
                )
                .ok()
                .map(|id| ("skill", id));
        }
        if link.is_none() {
            if let Some(p) = bundle.paths.as_ref().and_then(|v| v.first()) {
                link = tx
                    .query_row(
                        "SELECT id FROM Path WHERE title = ?1",
                        params![p.title],
                        |r| r.get(0),
                    )
                    .ok()
                    .map(|id| ("path", id));
            }
        }
        if link.is_none() {
            if let Some(c) = bundle.review_cards.as_ref().and_then(|v| v.first()) {
                link = tx
                    .query_row(
                        "SELECT id FROM ReviewCard WHERE source_ref = ?1 ORDER BY id DESC LIMIT 1",
                        params![c.source_ref],
                        |r| r.get(0),
                    )
                    .ok()
                    .map(|id| ("review_card", id));
            }
        }
        if let Some((entity_type, entity_id)) = link {
            tx.execute(
                "INSERT INTO NoteLink(vault_rel_path, entity_type, entity_id, hash, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(vault_rel_path) DO UPDATE SET
                   entity_type = excluded.entity_type,
                   entity_id = excluded.entity_id,
                   hash = excluded.hash,
                   updated_at = excluded.updated_at",
                params![rel, entity_type, entity_id, hash, now_iso()],
            )?;
        }
    }
    Ok(())
}

fn record_import(db: &Db, file: &str, result: &ImportResult) {
    if let Ok(conn) = db.0.lock() {
        let errors = if result.errors.is_empty() {
            None
        } else {
            Some(result.errors.join("; "))
        };
        let _ = conn.execute(
            "INSERT INTO ImportRecord(file, at, count, errors) VALUES(?1, ?2, ?3, ?4)",
            params![file, now_iso(), result.imported as i64, errors],
        );
    }
}

#[tauri::command]
pub fn import_records(db: State<Db>) -> CmdResult<Vec<ImportRecordRow>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt =
        conn.prepare("SELECT id, file, at, count, errors FROM ImportRecord ORDER BY id DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok(ImportRecordRow {
            id: r.get(0)?,
            file: r.get(1)?,
            at: r.get(2)?,
            count: r.get(3)?,
            errors: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // cancel 标志是进程级全局量，涉及写库的测试串行执行，避免互相干扰。
    static CANCEL_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn markdown_frontmatter_maps_to_entities() {
        let text = "---\ntitle: 贝叶斯定理\nskill: 统计学\npath: 统计课程\nkeep_me: 原样保留\n---\n正文\n";
        let b = markdown_to_bundle(text, "notes/贝叶斯.md", "abc".into());
        assert_eq!(b.skills.as_ref().unwrap()[0].name, "统计学");
        assert_eq!(b.paths.as_ref().unwrap()[0].title, "统计课程");
        let card = &b.review_cards.as_ref().unwrap()[0];
        assert_eq!(card.source_ref, "贝叶斯定理");
        assert_eq!(card.source_type.as_deref(), Some("note"));
    }

    #[test]
    fn markdown_without_frontmatter_imports_nothing() {
        let b = markdown_to_bundle("只有正文，没有 frontmatter。\n", "notes/plain.md", "def".into());
        assert!(b.skills.is_none());
        assert!(b.paths.is_none());
        assert!(b.review_cards.is_none());
    }

    #[test]
    fn json_bundle_parses_and_rolls_back_on_error() {
        let _guard = CANCEL_TEST_LOCK.lock().unwrap();
        IMPORT_CANCELLED.store(false, Ordering::SeqCst);
        // 同一事务内：先插入一条技能，再插入非法 type 的路径 → 整体回滚
        let dir = std::env::temp_dir().join(format!("shiji-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        let mut conn = db.0.lock().unwrap();
        let tx = conn.transaction().unwrap();
        let bundle: JsonBundle = serde_json::from_str(
            r#"{"skills":[{"name":"测试技能"}],"paths":[{"title":"坏路径","type":"invalid"}]}"#,
        )
        .unwrap();
        let mut result = ImportResult {
            file: "t.json".into(),
            imported: 0,
            skipped: 0,
            errors: vec![],
            hints: vec![],
            note_path: None,
        };
        assert!(write_bundle(&tx, &bundle, &mut result).is_err());
        tx.rollback().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM Skill", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "回滚后不应留下半写入");
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_rejects_bad_enum_before_write() {
        let bundle: JsonBundle = serde_json::from_str(
            r#"{"paths":[{"title":"坏路径","type":"invalid"}]}"#,
        )
        .unwrap();
        let mut issues = Vec::new();
        validate_bundle(&bundle, &mut issues);
        assert!(issues.iter().any(|e| e.contains("类型非法")));
    }

    #[test]
    fn markdown_import_creates_notelink() {
        let _guard = CANCEL_TEST_LOCK.lock().unwrap();
        IMPORT_CANCELLED.store(false, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("shiji-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        let text = "---\ntitle: 贝叶斯定理\nskill: 统计学\n---\n正文\n";
        let bundle = markdown_to_bundle(text, "notes/贝叶斯.md", "hash123".into());
        let mut result = ImportResult {
            file: "贝叶斯.md".into(),
            imported: 0,
            skipped: 0,
            errors: vec![],
            hints: vec![],
            note_path: None,
        };
        {
            let mut conn = db.0.lock().unwrap();
            let tx = conn.transaction().unwrap();
            write_bundle(&tx, &bundle, &mut result).unwrap();
            tx.commit().unwrap();

            let (entity_type, entity_id, hash): (String, i64, String) = conn
                .query_row(
                    "SELECT entity_type, entity_id, hash FROM NoteLink WHERE vault_rel_path = ?1",
                    params!["notes/贝叶斯.md"],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(entity_type, "skill");
            assert_eq!(hash, "hash123");
            assert!(entity_id > 0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn outside_file_is_copied_into_vault_and_same_content_reused() {
        let dir = std::env::temp_dir().join(format!("shiji-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = dir.join("vault");
        std::fs::create_dir_all(&vault).unwrap();
        let src = dir.join("外部笔记.md");
        std::fs::write(&src, "# 报行合一\n正文\n").unwrap();
        let src_str = src.to_str().unwrap().to_string();

        let (rel, created) = copy_into_vault(&vault, &src_str, "外部笔记.md").unwrap();
        assert_eq!(rel, "导入/外部笔记.md");
        assert!(created, "库外文件应复制进 导入/");
        assert!(vault.join(&rel).exists());

        // 同一份内容再导一次：复用，不再产生副本
        let (rel2, created2) = copy_into_vault(&vault, &src_str, "外部笔记.md").unwrap();
        assert_eq!(rel2, rel);
        assert!(!created2);

        // 同名但内容不同：加序号，不覆盖已有笔记
        std::fs::write(&src, "# 报行合一（改）\n新正文\n").unwrap();
        let (rel3, created3) = copy_into_vault(&vault, &src_str, "外部笔记.md").unwrap();
        assert_eq!(rel3, "导入/外部笔记-2.md");
        assert!(created3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rel_in_vault_detects_inside_and_outside() {
        let dir = std::env::temp_dir().join(format!("shiji-rel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = dir.join("vault");
        std::fs::create_dir_all(vault.join("保险学")).unwrap();
        let inside = vault.join("保险学/甲.md");
        std::fs::write(&inside, "x").unwrap();
        let outside = dir.join("乙.md");
        std::fs::write(&outside, "x").unwrap();

        assert_eq!(
            rel_in_vault(&vault, inside.to_str().unwrap()).as_deref(),
            Some("保险学/甲.md")
        );
        assert!(rel_in_vault(&vault, outside.to_str().unwrap()).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_flag_aborts_write_without_rows() {
        let _guard = CANCEL_TEST_LOCK.lock().unwrap();
        IMPORT_CANCELLED.store(true, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("shiji-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        let bundle: JsonBundle =
            serde_json::from_str(r#"{"skills":[{"name":"取消测试技能"}]}"#).unwrap();
        let mut result = ImportResult {
            file: "cancel.json".into(),
            imported: 0,
            skipped: 0,
            errors: vec![],
            hints: vec![],
            note_path: None,
        };
        {
            let mut conn = db.0.lock().unwrap();
            let tx = conn.transaction().unwrap();
            assert!(write_bundle(&tx, &bundle, &mut result).is_err());
            tx.rollback().unwrap();
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM Skill", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0, "取消后不应写入任何行");
        }
        IMPORT_CANCELLED.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
