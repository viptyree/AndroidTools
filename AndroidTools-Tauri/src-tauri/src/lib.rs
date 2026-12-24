pub mod commands;
pub mod context;
pub mod db;
pub mod domain;
pub mod error;
pub mod runtime;
pub mod security;
pub mod services;
pub mod workflow;

use context::AppContext;
use db::Database;
use runtime::process::SystemRunner;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db = Arc::new(Database::open(&data_dir.join("androidtools.db"))?);
            let _ = db.mark_interrupted_runs();
            let runner = Arc::new(SystemRunner);
            let ctx = AppContext::new(db, runner, Some(app.handle().clone()));
            app.manage(ctx);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::system_get_status,
            commands::system::system_detect_tools,
            commands::system::system_install_tool,
            commands::system::system_set_tool_path,
            commands::devices::adb_list_devices,
            commands::devices::adb_select_device,
            commands::devices::adb_pair,
            commands::devices::adb_connect,
            commands::devices::adb_disconnect,
            commands::devices::adb_server_action,
            commands::devices::adb_device_info,
            commands::devices::adb_reboot,
            commands::devices::adb_root_status,
            commands::devices::adb_metrics,
            commands::apps::apps_list,
            commands::apps::apps_install,
            commands::apps::apps_install_multiple,
            commands::apps::apps_uninstall,
            commands::apps::apps_extract,
            commands::apps::apps_launch,
            commands::apps::apps_force_stop,
            commands::apps::apps_clear_data,
            commands::apps::apps_package_info,
            commands::apps::apps_set_enabled,
            commands::apk::apk_import,
            commands::apk::apk_analyze,
            commands::apk::apk_jadx,
            commands::apk::apk_decode,
            commands::apk::apk_build,
            commands::apk::apk_align,
            commands::apk::apk_sign,
            commands::apk::apk_verify,
            commands::apk::apk_diff,
            commands::apk::apk_search,
            commands::apk::apk_preview,
            commands::apk::apk_list_dir,
            commands::apk::apk_recent,
            commands::files::files_list_local,
            commands::files::files_list_remote,
            commands::files::files_push,
            commands::files::files_pull,
            commands::files::files_mkdir,
            commands::files::files_rename,
            commands::files::files_delete,
            commands::files::files_preview,
            commands::files::files_add_favorite,
            commands::files::files_list_favorites,
            commands::files::files_remove_favorite,
            commands::files::files_recent,
            commands::files::files_export_text,
            commands::media::media_screenshot,
            commands::media::media_latest_screenshots,
            commands::media::media_record,
            commands::media::media_scrcpy_start,
            commands::media::media_scrcpy_stop,
            commands::media::media_ocr,
            commands::media::media_history,
            commands::media::media_save_png,
            commands::terminal::terminal_open,
            commands::terminal::terminal_send_input,
            commands::terminal::terminal_resize,
            commands::terminal::terminal_close,
            commands::terminal::terminal_logcat_start,
            commands::terminal::terminal_logcat_stop,
            commands::terminal::terminal_run_preset,
            commands::tasks::tasks_list,
            commands::tasks::tasks_get,
            commands::tasks::tasks_cancel,
            commands::tasks::tasks_retry,
            commands::tasks::tasks_export_log,
            commands::tasks::tasks_clear,
            commands::workflow::workflow_catalog,
            commands::workflow::workflow_list,
            commands::workflow::workflow_get,
            commands::workflow::workflow_save,
            commands::workflow::workflow_delete,
            commands::workflow::workflow_validate,
            commands::workflow::workflow_dry_run,
            commands::workflow::workflow_run,
            commands::workflow::workflow_pause,
            commands::workflow::workflow_resume,
            commands::workflow::workflow_cancel,
            commands::workflow::workflow_approve,
            commands::workflow::workflow_history,
            commands::workflow::workflow_run_detail,
            commands::workflow::workflow_import,
            commands::workflow::workflow_export,
            commands::workflow::workflow_recover,
            commands::workflow::workflow_templates_validate,
            commands::settings::settings_get,
            commands::settings::settings_update,
            commands::settings::settings_export,
            commands::settings::settings_diagnostics,
            commands::settings::settings_import_legacy,
            commands::settings::settings_ai_invoke
        ])
        .run(tauri::generate_context!())
        .expect("error while running AndroidTools");
}
