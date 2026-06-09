use std::path::PathBuf;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Json file does not exist")]
    FileNotFound { path: PathBuf },

    #[error("{path} is not a valid chat format.")]
    InvalidChatFormat { path: PathBuf },

    #[error("argument error: {message}")]
    Argument { message: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid VOD URL or ID: {message}")]
    InvalidVodInput { message: String },

    #[error("clip URLs are not supported in MVP")]
    ClipNotSupported,

    #[error("unauthorized: {message}")]
    Unauthorized { message: String },

    #[error("invalid OAuth token: {message}")]
    InvalidOAuth { message: String },

    #[error("job error: {message}")]
    Job { message: String },

    #[error("ffmpeg error: {message}")]
    Ffmpeg { message: String },

    #[error("config error: {0}")]
    Config(#[from] toml::de::Error),

    #[error("config write error: {0}")]
    ConfigWrite(#[from] toml::ser::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("{0}")]
    Other(String),
}
