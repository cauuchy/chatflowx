use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chat_transformer_core::config::{load, save, AppSettings};
use reqwest::Client;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::commands::OauthTokenPromptEvent;

pub struct JobHandle {
    pub cancel: CancellationToken,
}

pub struct AppState {
    pub client: Client,
    pub settings_path: PathBuf,
    pub settings: Mutex<AppSettings>,
    pub jobs: Arc<Mutex<HashMap<String, JobHandle>>>,
    oauth_prompts: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl AppState {
    pub fn new() -> Self {
        let settings_path = settings_file_path();
        let settings = load(&settings_path).unwrap_or_default().normalized();
        Self {
            client: Client::new(),
            settings_path,
            settings: Mutex::new(settings),
            jobs: Arc::new(Mutex::new(HashMap::new())),
            oauth_prompts: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_settings(&self) -> AppSettings {
        self.settings.lock().unwrap().clone().normalized()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<(), String> {
        let settings = settings.normalized();
        if let Some(parent) = self.settings_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        save(&self.settings_path, &settings).map_err(|e| e.to_string())?;
        *self.settings.lock().unwrap() = settings;
        Ok(())
    }

    pub async fn wait_oauth_prompt(
        &self,
        app: &AppHandle,
        job_id: &str,
    ) -> Result<bool, String> {
        let (tx, rx) = oneshot::channel();
        self.oauth_prompts
            .lock()
            .unwrap()
            .insert(job_id.to_string(), tx);
        app.emit(
            "oauth-token-prompt",
            OauthTokenPromptEvent {
                job_id: job_id.to_string(),
            },
        )
        .map_err(|e| e.to_string())?;
        rx.await
            .map_err(|_| "OAuth確認が完了しませんでした".to_string())
    }

    pub fn respond_oauth_prompt(&self, job_id: &str, proceed: bool) -> Result<(), String> {
        let tx = self.oauth_prompts.lock().unwrap().remove(job_id);
        match tx {
            Some(tx) => tx
                .send(proceed)
                .map_err(|_| "OAuth確認が完了しませんでした".to_string()),
            None => Err(format!("OAuth確認が見つかりません: {job_id}")),
        }
    }
}

fn settings_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ChatFlowX")
        .join("settings.toml")
}
