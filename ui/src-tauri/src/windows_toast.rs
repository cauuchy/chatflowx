//! Windows トースト通知のアプリ名・アイコンを正しく表示するための AUMID 登録と送信。

const APP_DISPLAY_NAME: &str = "ChatFlowX";

/// プロセスとレジストリに AppUserModelID を登録する。
pub fn register_identity(app_id: &str) -> Result<(), String> {
    set_process_app_id(app_id)?;
    register_app_id_in_registry(app_id)?;
    Ok(())
}

fn set_process_app_id(app_id: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    let wide: Vec<u16> = OsStr::new(app_id).encode_wide().chain([0]).collect();
    let hr = unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
    if hr < 0 {
        return Err(format!(
            "SetCurrentProcessExplicitAppUserModelID failed: {hr}"
        ));
    }
    Ok(())
}

fn register_app_id_in_registry(app_id: &str) -> Result<(), String> {
    use windows_registry::CURRENT_USER;

    let icon_path = std::env::current_exe().map_err(|e| e.to_string())?;
    let key_path = format!(r"Software\Classes\AppUserModelId\{app_id}");
    let key = CURRENT_USER.create(&key_path).map_err(|e| e.to_string())?;
    key.set_string("DisplayName", APP_DISPLAY_NAME)
        .map_err(|e| e.to_string())?;
    key.set_string("IconBackgroundColor", "0")
        .map_err(|e| e.to_string())?;
    key.set_hstring("IconUri", &icon_path.as_path().into())
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn show_toast(app_id: &str, title: &str, body: &str) -> Result<(), String> {
    use tauri_winrt_notification::{Duration, Sound, Toast};

    Toast::new(app_id)
        .title(title)
        .text1(body)
        .sound(Some(Sound::Default))
        .duration(Duration::Short)
        .show()
        .map_err(|e| format!("{e:?}"))?;
    Ok(())
}
