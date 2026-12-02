//! vault 双向同步：notify 递归监听 + 500ms 防抖 + 忽略表防自触发。
//!
//! 状态机（对单个文件）：
//!   外部变更 → 防抖 → 读文件算 hash
//!     ├─ 没有 NoteLink：用户自己的笔记，忽略
//!     ├─ hash 与 NoteLink 一致：无实质变化，忽略
//!     └─ hash 不同：以 vault 为准同步入库（写 hash、pg_level → Skill.level）
//!
//! 平台侧写回时先登记忽略表，2 秒内同一路径的事件直接丢掉，避免写一次同步一次的回环。

use crate::db::{now_iso, AppError, CmdResult, Db};
use crate::vault::frontmatter::FrontmatterDoc;
use crate::vault::{sha256_hex, vault_path_from_settings};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const DEBOUNCE: Duration = Duration::from_millis(500);
const IGNORE_WINDOW: Duration = Duration::from_secs(2);

static IGNORE: OnceLock<Mutex<HashMap<PathBuf, Instant>>> = OnceLock::new();
static WATCH_PATH: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn watch_path_slot() -> &'static Mutex<Option<String>> {
    WATCH_PATH.get_or_init(|| Mutex::new(None))
}

/// 当前监听状态（含被监听的目录）。
pub fn status() -> WatchStatus {
    let path = watch_path_slot().lock().ok().and_then(|p| p.clone());
    WatchStatus {
        watching: path.is_some(),
        path,
    }
}

fn ignore_map() -> &'static Mutex<HashMap<PathBuf, Instant>> {
    IGNORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 平台写回前登记，watcher 在窗口期内忽略该文件事件。
pub fn ignore_paths(paths: &[PathBuf]) {
    if let Ok(mut map) = ignore_map().lock() {
        let until = Instant::now() + IGNORE_WINDOW;
        for p in paths {
            map.insert(p.clone(), until);
        }
    }
}

fn is_ignored(path: &Path) -> bool {
    let Ok(mut map) = ignore_map().lock() else {
        return false;
    };
    map.retain(|_, until| *until > Instant::now());
    map.contains_key(path)
}

/// 监听句柄：只负责持有 watcher，drop 即停止监听。
#[derive(Default)]
pub struct VaultWatcher(pub Mutex<Option<RecommendedWatcher>>);

#[derive(Debug, Serialize, Clone)]
pub struct WatchStatus {
    pub watching: bool,
    pub path: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct VaultChange {
    pub rel_path: String,
    pub kind: String,
}

fn should_skip(path: &Path) -> bool {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if name.starts_with('.') || name.ends_with(".bak") || name.ends_with(".tmp") {
        return true;
    }
    let text = path.to_string_lossy();
    if text.contains("/.obsidian/") || text.contains("/.trash/") || text.contains("/.git/") {
        return true;
    }
    // 只关心 markdown，其余扩展名一律跳过
    path.extension().and_then(|s| s.to_str()) != Some("md")
}

/// 外部改动同步入库；返回是否真的写入了数据库。
pub fn apply_external_change(db: &Db, vault: &Path, rel: &str) -> CmdResult<bool> {
    let full = vault.join(rel);
    if !full.is_file() {
        return Ok(false);
    }
    let text = match std::fs::read(&full) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
        Err(_) => return Ok(false),
    };
    let hash = sha256_hex(text.as_bytes());
    let doc = FrontmatterDoc::parse(&text);
    let level = doc.get("pg_level").and_then(|v| v.trim().parse::<i64>().ok());

    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let stored: Option<(String, i64, String)> = conn
        .query_row(
            "SELECT hash, entity_id, entity_type FROM NoteLink WHERE vault_rel_path = ?1",
            params![rel],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let Some((old_hash, entity_id, entity_type)) = stored else {
        return Ok(false);
    };
    if old_hash == hash {
        return Ok(false);
    }
    conn.execute(
        "UPDATE NoteLink SET hash = ?2, updated_at = ?3 WHERE vault_rel_path = ?1",
        params![rel, hash, now_iso()],
    )?;
    if let (Some(level), "skill") = (level, entity_type.as_str()) {
        let clamped = level.clamp(1, 5);
        conn.execute(
            "UPDATE Skill SET level = ?2 WHERE id = ?1",
            params![entity_id, clamped],
        )?;
    }
    Ok(true)
}

/// 后台防抖线程：同一文件 500ms 内只处理一次。
fn debounce_loop(app: AppHandle, rx: std::sync::mpsc::Receiver<Event>, vault: PathBuf) {
    let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => {
                for path in event.paths {
                    if should_skip(&path) {
                        continue;
                    }
                    if !path.starts_with(&vault) {
                        continue;
                    }
                    pending.insert(path, Instant::now());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        let ready: Vec<PathBuf> = pending
            .iter()
            .filter(|(_, at)| now.duration_since(**at) >= DEBOUNCE)
            .map(|(p, _)| p.clone())
            .collect();
        for path in ready {
            pending.remove(&path);
            if is_ignored(&path) {
                continue;
            }
            let Some(db) = app.try_state::<Db>() else {
                continue;
            };
            let rel = match path.strip_prefix(&vault) {
                Ok(r) => r.to_string_lossy().to_string(),
                Err(_) => continue,
            };
            if let Ok(true) = apply_external_change(&db, &vault, &rel) {
                let _ = app.emit(
                    "vault://changed",
                    VaultChange {
                        rel_path: rel,
                        kind: "vault".into(),
                    },
                );
            }
        }
    }
}

/// 开始监听；重复调用会先停掉旧的。
pub fn start(app: &AppHandle, db: &Db) -> CmdResult<WatchStatus> {
    let vault = vault_path_from_settings(db)?;
    stop(app);
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(ev) = res {
            let _ = tx.send(ev);
        }
    })
    .map_err(|e| AppError(format!("无法创建文件监听：{e}")))?;
    watcher
        .watch(&vault, RecursiveMode::Recursive)
        .map_err(|e| AppError(format!("无法监听笔记目录：{e}")))?;

    {
        let state = app.state::<VaultWatcher>();
        let mut slot = state.0.lock().map_err(|e| AppError(e.to_string()))?;
        *slot = Some(watcher);
    }
    if let Ok(mut p) = watch_path_slot().lock() {
        *p = Some(vault.to_string_lossy().to_string());
    }
    let vault_clone = vault.clone();
    std::thread::spawn(move || debounce_loop(handle, rx, vault_clone));
    Ok(WatchStatus {
        watching: true,
        path: Some(vault.to_string_lossy().to_string()),
    })
}

pub fn stop(app: &AppHandle) {
    if let Some(state) = app.try_state::<VaultWatcher>() {
        if let Ok(mut slot) = state.0.lock() {
            *slot = None;
        }
    }
    if let Ok(mut p) = watch_path_slot().lock() {
        *p = None;
    }
}

#[tauri::command]
pub fn vault_watch_start(app: AppHandle, db: State<Db>) -> CmdResult<WatchStatus> {
    start(&app, db.inner())
}

#[tauri::command]
pub fn vault_watch_stop(app: AppHandle) -> CmdResult<WatchStatus> {
    stop(&app);
    Ok(WatchStatus {
        watching: false,
        path: None,
    })
}

#[tauri::command]
pub fn vault_watch_status() -> CmdResult<WatchStatus> {
    Ok(status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_edit_updates_hash_and_skill_level() {
        let dir = std::env::temp_dir().join(format!("shiji-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        std::fs::create_dir_all(dir.join("db")).unwrap();
        let db = Db::open(dir.join("db")).unwrap();
        let vault = dir.join("vault");
        let rel = "统计/贝叶斯.md";
        let full = vault.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();

        let original = "---\ntitle: 贝叶斯\npg_id: 1\npg_level: 2\n---\n正文\n";
        std::fs::write(&full, original).unwrap();
        let old_hash = sha256_hex(original.as_bytes());
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO Skill(name, level) VALUES('统计', 2)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO NoteLink(vault_rel_path, entity_type, entity_id, hash, updated_at)
                 VALUES(?1,'skill',1,?2,'t')",
                params![rel, old_hash],
            )
            .unwrap();
        }

        // 外部只改标题 → 同步 hash，等级不动
        let edited = original.replace("title: 贝叶斯", "title: 贝叶斯定理");
        std::fs::write(&full, &edited).unwrap();
        assert!(apply_external_change(&db, &vault, rel).unwrap());
        // 同样内容再跑一次应判定「无变化」
        assert!(!apply_external_change(&db, &vault, rel).unwrap());

        // 外部改 pg_level → 回到 Skill.level
        let leveled = edited.replace("pg_level: 2", "pg_level: 5");
        std::fs::write(&full, &leveled).unwrap();
        assert!(apply_external_change(&db, &vault, rel).unwrap());
        let conn = db.0.lock().unwrap();
        let level: i64 = conn
            .query_row("SELECT level FROM Skill WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(level, 5);
        drop(conn);

        // 没有 NoteLink 的普通笔记不动库
        let plain = vault.join("随手记.md");
        std::fs::write(&plain, "无关内容").unwrap();
        assert!(!apply_external_change(&db, &vault, "随手记.md").unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skip_rules_exclude_obsidian_and_backups() {
        assert!(should_skip(Path::new("/v/.obsidian/app.md")));
        assert!(should_skip(Path::new("/v/笔记.md.bak")));
        assert!(should_skip(Path::new("/v/.DS_Store")));
        assert!(!should_skip(Path::new("/v/笔记/贝叶斯.md")));
        assert!(should_skip(Path::new("/v/图片.png")));
    }

    #[test]
    fn ignore_window_swallows_self_trigger() {
        let p = PathBuf::from("/tmp/shiji-ignore-test.md");
        ignore_paths(&[p.clone()]);
        assert!(is_ignored(&p), "写回后 2 秒内应忽略自身事件");
        assert!(!is_ignored(Path::new("/tmp/other.md")));
    }
}
