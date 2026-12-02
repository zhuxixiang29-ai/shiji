mod commands;
mod db;
mod sm2;
mod vault;

use db::Db;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            use tauri::Manager;
            // 默认写入系统应用数据目录；SHIJI_DATA_DIR 可指定其它目录（便携/开发用）
            let dir = match std::env::var("SHIJI_DATA_DIR") {
                Ok(p) if !p.trim().is_empty() => std::path::PathBuf::from(p),
                _ => app
                    .path()
                    .app_data_dir()
                    .map_err(|e| format!("无法定位应用数据目录: {e}"))?,
            };
            let db = Db::open(dir).map_err(|e| e.0)?;
            app.manage(db);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::setting_get,
            commands::settings::setting_set,
            commands::skill::skill_tree,
            commands::skill::skill_create,
            commands::skill::skill_update,
            commands::skill::skill_delete,
            commands::skill::skill_radar,
            commands::path::path_list,
            commands::path::path_get,
            commands::path::path_create,
            commands::path::path_update,
            commands::path::path_delete,
            commands::path::milestone_create,
            commands::path::milestone_update,
            commands::path::milestone_toggle_done,
            commands::path::milestone_delete,
            commands::path::path_next_actions,
            commands::review::review_due_list,
            commands::review::review_card_create,
            commands::review::review_grade,
            commands::review::review_stats,
            commands::study::session_add,
            commands::study::session_stats,
            commands::today::today_summary,
            commands::diary::diary_create,
            commands::diary::diary_update,
            commands::diary::diary_delete,
            commands::diary::diary_list,
            commands::weekly::weekly_data,
            commands::weekly::weekly_report_get,
            commands::weekly::weekly_report_generate,
            commands::weekly::weekly_report_reset,
            commands::weekly::weekly_report_save,
            commands::weekly::weekly_report_list,
            commands::import::import_files,
            commands::import::import_cancel,
            commands::import::import_records,
            commands::vault::vault_status,
            commands::vault::vault_pick,
            commands::vault::vault_scan,
            commands::vault::note_links,
            commands::vault::vault_write,
            commands::vault::vault_resolve_conflict,
            commands::vault_sync::vault_sync_skill_level,
        ])
        .run(tauri::generate_context!())
        .expect("启动拾级失败");
}
