use std::path::PathBuf;

use chat_transformer_core::config::AppSettings;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::job_runner::{cancel_job, spawn_job};
use crate::preview::fetch_vod_preview as fetch_preview;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VodPreview {
    pub vod_id: u64,
    pub title: Option<String>,
    pub streamer: Option<String>,
    pub length_seconds: Option<f64>,
    pub game: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartJobRequest {
    pub vod_input: String,
    pub output_path: String,
    pub vod_length_seconds: Option<f64>,
    pub trim_beginning: Option<f64>,
    pub trim_ending: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub job_id: String,
    pub phase: String,
    pub overall_percent: f64,
    pub video_percent: f64,
    pub chat_percent: f64,
    pub render_percent: f64,
    pub composite_percent: f64,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobDoneEvent {
    pub job_id: String,
    pub output_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobFailedEvent {
    pub job_id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OauthTokenPromptEvent {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RespondOauthPromptRequest {
    pub job_id: String,
    pub proceed: bool,
}

#[tauri::command]
pub fn parse_vod_input(input: String) -> Result<u64, String> {
    chat_transformer_core::url::parse_vod_id(&input).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_vod_preview_cmd(
    state: State<'_, AppState>,
    input: String,
) -> Result<VodPreview, String> {
    fetch_preview(&state.client, &input).await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateTrimRequest {
    pub trim_beginning: Option<f64>,
    pub trim_ending: Option<f64>,
    pub vod_length_seconds: Option<f64>,
}

#[tauri::command]
pub fn validate_trim_cmd(request: ValidateTrimRequest) -> Result<(), String> {
    chat_transformer_core::validate_trim(
        request.trim_beginning,
        request.trim_ending,
        request.vod_length_seconds,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: StartJobRequest,
) -> Result<String, String> {
    chat_transformer_core::validate_trim(
        request.trim_beginning,
        request.trim_ending,
        None,
    )
    .map_err(|e| e.to_string())?;

    let job_id = uuid::Uuid::new_v4().to_string();
    spawn_job(app, &state, job_id.clone(), request)?;
    Ok(job_id)
}

#[tauri::command]
pub async fn cancel_job_cmd(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    cancel_job(&state, &job_id)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.get_settings()
}

#[tauri::command]
pub fn list_system_fonts() -> Vec<String> {
    chat_transformer_core::chat::list_system_fonts()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.save_settings(settings)
}

#[tauri::command]
pub fn respond_oauth_prompt(
    state: State<'_, AppState>,
    request: RespondOauthPromptRequest,
) -> Result<(), String> {
    state.respond_oauth_prompt(&request.job_id, request.proceed)
}

fn resolve_user_path(path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    if path.is_absolute() {
        return path;
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(path)
}

#[tauri::command]
pub fn open_output_folder(path: String) -> Result<(), String> {
    let path = resolve_user_path(&path);
    let folder = if path.is_file() {
        path.parent().unwrap_or(&path)
    } else {
        path.as_path()
    };
    open::that(folder).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_output_file(path: String) -> Result<(), String> {
    let path = resolve_user_path(&path);
    if !path.is_file() {
        return Err(format!("file not found: {}", path.display()));
    }
    open::that(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn notify_video_complete(app: AppHandle, output_path: String) -> Result<(), String> {
    crate::notify::notify_video_complete(&app, &output_path)
}
