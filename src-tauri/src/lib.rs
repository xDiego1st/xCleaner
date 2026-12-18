mod commands;
mod tray;

use commands::AppState;
use tauri::WindowEvent;
use xcleaner_core::config::load_config;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .manage(AppState::default())
        .setup(|app| {
            tray::setup_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if load_config().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_overview,
            commands::run_smart_scan,
            commands::execute_selected_cleanup,
            commands::get_laravel_projects,
            commands::clean_laravel_project,
            commands::scan_space_lens_cmd,
            commands::trash_space_item,
            commands::get_config_cmd,
            commands::save_config_cmd,
            commands::add_whitelist_cmd,
            commands::remove_whitelist_cmd,
            commands::get_schedule_status_cmd,
            commands::set_schedule_cmd,
            commands::get_cleanup_history_cmd,
            commands::reveal_in_finder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running xCleaner application");
}
