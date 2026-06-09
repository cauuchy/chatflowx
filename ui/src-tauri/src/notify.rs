use std::path::Path;

use tauri::{AppHandle, Runtime};

const APP_TITLE: &str = "ChatFlowX";

fn output_file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}

pub fn notify_video_complete<R: Runtime>(app: &AppHandle<R>, output_path: &str) -> Result<(), String> {
    let file_name = output_file_name(output_path);
    let body = format!("動画の作成が完了しました: {file_name}");
    let app_id = app.config().identifier.clone();

    #[cfg(windows)]
    {
        return crate::windows_toast::show_toast(&app_id, APP_TITLE, &body);
    }

    #[cfg(not(windows))]
    {
        use tauri_plugin_notification::NotificationExt;

        let mut builder = app.notification().builder().title(APP_TITLE).body(body);
        #[cfg(target_os = "linux")]
        {
            builder = builder.sound("message-new-instant");
        }
        #[cfg(target_os = "macos")]
        {
            builder = builder.sound("Ping");
        }
        builder.show().map_err(|e| e.to_string())?;
        Ok(())
    }
}
