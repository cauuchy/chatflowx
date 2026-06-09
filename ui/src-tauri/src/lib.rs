pub mod commands;
pub mod job_runner;
pub mod notify;
pub mod preview;
pub mod state;

#[cfg(windows)]
mod windows_toast;

use commands::{
    cancel_job_cmd, fetch_vod_preview_cmd, get_settings, list_system_fonts, notify_video_complete,
    open_output_file, open_output_folder, parse_vod_input, respond_oauth_prompt, save_settings,
    start_job, validate_trim_cmd,
};
use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .setup(|app| {
            #[cfg(windows)]
            {
                let app_id = app.config().identifier.clone();
                if let Err(error) = windows_toast::register_identity(&app_id) {
                    eprintln!("Windows toast identity registration failed: {error}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            parse_vod_input,
            fetch_vod_preview_cmd,
            start_job,
            cancel_job_cmd,
            get_settings,
            list_system_fonts,
            save_settings,
            respond_oauth_prompt,
            open_output_folder,
            open_output_file,
            validate_trim_cmd,
            notify_video_complete
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
