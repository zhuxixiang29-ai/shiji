mod commands;
mod dates;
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
            // 启动即清过期回收站、每日首次启动自动备份；都失败不影响启动
            commands::backup::purge_expired_on_start(&db);
            if let Err(e) = commands::backup::daily_backup_if_needed(&db) {
                eprintln!("自动备份失败：{e}");
            }
            app.manage(db);
            app.manage(commands::vault_watch::VaultWatcher::default());
            // 提醒调度：60 秒一轮，首轮补发错过的（只在应用运行时生效）
            commands::reminder::start_scheduler(app.handle().clone());
            // 已配置笔记目录就直接开始监听；失败只记日志，不影响使用
            {
                use tauri::Manager;
                let handle = app.handle().clone();
                if let Some(db) = app.try_state::<Db>() {
                    if let Err(e) = commands::vault_watch::start(&handle, &db) {
                        eprintln!("笔记目录监听未启动：{e}");
                    }
                    // 笔记索引为空但目录已配置：后台补扫一次，
                    // 免得升级上来的用户在「笔记」页看到空白却不知道为什么
                    let need_scan = db
                        .0
                        .lock()
                        .map(|conn| {
                            let count: i64 = conn
                                .query_row("SELECT COUNT(*) FROM Note", [], |r| r.get(0))
                                .unwrap_or(0);
                            count == 0
                        })
                        .unwrap_or(false);
                    if need_scan {
                        let handle = handle.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            use tauri::Manager;
                            let db = handle.state::<Db>();
                            match crate::vault::vault_path_from_settings(&db) {
                                Ok(vault) => {
                                    if let Err(e) =
                                        crate::vault::scanner::scan(&db, &vault, Some(&handle))
                                    {
                                        eprintln!("补扫笔记库失败：{e}");
                                    }
                                }
                                Err(_) => { /* 没配置目录，什么也不做 */ }
                            }
                        });
                    }
                }
            }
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
            commands::goal::domain_list,
            commands::goal::domain_save,
            commands::goal::domain_delete,
            commands::goal::domain_reorder,
            commands::goal::goal_list,
            commands::goal::goal_get,
            commands::goal::goal_save,
            commands::goal::goal_set_status,
            commands::goal::goal_set_progress,
            commands::goal::goal_delete,
            commands::goal::goal_metric_save,
            commands::goal::goal_metric_delete,
            commands::goal::goal_metric_refresh,
            commands::goal::goal_achievements,
            commands::retro::retro_period,
            commands::retro::retro_stats,
            commands::retro::retro_get,
            commands::retro::retro_list,
            commands::retro::retro_save,
            commands::retro::retro_delete,
            commands::retro::retro_apply_drafts,
            commands::retro::stats_heatmap,
            commands::goal::plan_unlinked,
            commands::goal::plan_link_goal,
            commands::path::path_next_actions,
            commands::review::review_due_list,
            commands::review::review_card_create,
            commands::review::review_card_update,
            commands::review::review_card_suspend,
            commands::review::review_card_delete,
            commands::review::review_card_list,
            commands::review::review_queue,
            commands::review::review_grade,
            commands::review::review_undo,
            commands::review::review_stats,
            commands::ai::ai_config_get,
            commands::ai::ai_config_save,
            commands::ai::ai_set_key,
            commands::ai::ai_clear_key,
            commands::ai::ai_test_key,
            commands::ai::ai_summarize,
            commands::ai::ai_quiz,
            commands::ai::ai_ask,
            commands::ai::ai_daily_ask,
            commands::ai::ai_weekly_review,
            commands::ai::ai_week_form,
            commands::ai::ai_cancel,
            commands::backup::backup_create,
            commands::backup::backup_list,
            commands::backup::backup_restore,
            commands::backup::export_all,
            commands::backup::import_inspect,
            commands::backup::import_all,
            commands::backup::trash_list,
            commands::backup::trash_restore,
            commands::backup::trash_purge,
            commands::study::session_add,
            commands::study::session_stats,
            commands::today::today_summary,
            commands::today::today_board,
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
            commands::weekly::week_plan_stats,
            commands::weekly::week_next_plan_preview,
            commands::weekly::week_report_apply_suggestions,
            commands::weekly_form::week_form_get,
            commands::weekly_form::week_form_save,
            commands::weekly_form::week_form_submit,
            commands::weekly_form::week_form_reopen,
            commands::weekly_form::report_profile_get,
            commands::weekly_form::report_profile_save,
            commands::weekly_form::business_line_list,
            commands::weekly_form::business_line_create,
            commands::weekly_form::business_line_update,
            commands::weekly_form::business_line_archive,
            commands::weekly_form::business_line_reorder,
            commands::weekly_export::week_report_export,
            commands::plan::plan_list,
            commands::plan::plan_create,
            commands::plan::plan_update,
            commands::plan::plan_set_status,
            commands::plan::plan_set_progress,
            commands::plan::plan_postpone,
            commands::plan::plan_events,
            commands::plan::plan_delete,
            commands::tag::tag_list,
            commands::tag::tag_create,
            commands::tag::tag_rename,
            commands::tag::tag_delete,
            commands::tag::tag_merge,
            commands::tag::plan_set_tags,
            commands::template::template_list,
            commands::template::template_get,
            commands::template::template_save,
            commands::template::template_delete,
            commands::template::template_apply,
            commands::template::template_from_week,
            commands::template::template_from_plans,
            commands::template::plan_copy_last_week,
            commands::template::week_bounds,
            commands::search::global_search,
            commands::export::plan_export_csv,
            commands::export::timer_export_csv,
            commands::plan::plan_stats,
            commands::reminder::reminder_list,
            commands::reminder::reminder_save,
            commands::reminder::reminder_toggle,
            commands::reminder::reminder_delete,
            commands::reminder::reminder_due_now,
            commands::reminder::reminder_mark_fired,
            commands::timer::timer_record_create,
            commands::timer::timer_record_list,
            commands::timer::timer_record_set_note,
            commands::timer::timer_record_delete,
            commands::timer::timer_stats,
            commands::plan_import::plan_import_parse,
            commands::plan_import::plan_import_parse_text,
            commands::plan_import::plan_import_commit,
            commands::plan_import::plan_import_undo,
            commands::import::import_files,
            commands::import::import_cancel,
            commands::import::import_records,
            commands::vault::vault_status,
            commands::vault::vault_pick,
            commands::vault::vault_scan,
            commands::vault::vault_rescan,
            commands::vault::note_links,
            commands::vault::note_read,
            commands::note::note_list,
            commands::note::note_stats,
            commands::note::note_body,
            commands::note::note_reindex,
            commands::note::learning_guide_import,
            commands::vault::vault_write,
            commands::vault::vault_resolve_conflict,
            commands::vault_sync::vault_sync_skill_level,
            commands::vault_watch::vault_watch_start,
            commands::vault_watch::vault_watch_stop,
            commands::vault_watch::vault_watch_status,
        ])
        .run(tauri::generate_context!())
        .expect("启动拾级失败");
}
