use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde_json::json;

use crate::chat_log::gql::{parse_comment_response, GqlCommentResponse};
use crate::chat_log::types::{ChatRoot, FileInfo, Streamer, Version, Video};
use crate::chat_log::upgrade::upgrade_chat_json;
use crate::error::{Error, Result};
use crate::oauth::authorization_header;

const GQL_CLIENT_ID: &str = "kd1unb4b3q4t58fwlpcbzcbnm76a8fp";
const COMMENTS_SHA256: &str = "b70a3591ff0f4e0313d126c6a1502d79a1c02baebb288227c582044aa76adf6a";
const MAX_RETRIES: u32 = 10;

#[derive(Debug, Clone)]
pub struct ChatFetchOptions {
    pub vod_id: u64,
    pub output_path: PathBuf,
    pub gql_base_url: String,
    pub vod_length_seconds: Option<f64>,
    pub trim_start: Option<f64>,
    pub trim_end: Option<f64>,
    pub oauth: Option<String>,
}

impl Default for ChatFetchOptions {
    fn default() -> Self {
        Self {
            vod_id: 0,
            output_path: PathBuf::from("chat.json"),
            gql_base_url: "https://gql.twitch.tv/gql".into(),
            vod_length_seconds: None,
            trim_start: None,
            trim_end: None,
            oauth: None,
        }
    }
}

pub type ProgressFn = Arc<dyn Fn(f64) + Send + Sync>;

pub async fn fetch(
    client: &reqwest::Client,
    options: ChatFetchOptions,
    on_progress: Option<ProgressFn>,
) -> Result<ChatRoot> {
    let video_id = options.vod_id.to_string();
    let trim_start = options.trim_start.unwrap_or(0.0);
    let trim_end = options.trim_end;

    let mut all_comments = Vec::new();
    let mut cursor: Option<String> = None;
    let mut is_first = true;
    let mut error_count = 0u32;
    let video_created_at = Utc::now();

    loop {
        let body = if is_first {
            json!({
                "operationName": "VideoCommentsByOffsetOrCursor",
                "variables": {
                    "videoID": video_id,
                    "contentOffsetSeconds": trim_start as i64
                },
                "extensions": {
                    "persistedQuery": {
                        "version": 1,
                        "sha256Hash": COMMENTS_SHA256
                    }
                }
            })
        } else {
            json!({
                "operationName": "VideoCommentsByOffsetOrCursor",
                "variables": {
                    "videoID": video_id,
                    "cursor": cursor.clone().unwrap_or_default()
                },
                "extensions": {
                    "persistedQuery": {
                        "version": 1,
                        "sha256Hash": COMMENTS_SHA256
                    }
                }
            })
        };

        let response_text = match post_gql(client, &options, &body, options.oauth.as_deref()).await {
            Ok(text) => {
                error_count = error_count.saturating_sub(1);
                text
            }
            Err(e) => {
                error_count += 1;
                if error_count > MAX_RETRIES {
                    return Err(e);
                }
                tokio::time::sleep(backoff(error_count)).await;
                continue;
            }
        };

        let gql: GqlCommentResponse = match serde_json::from_str(&response_text) {
            Ok(v) => v,
            Err(e) => {
                error_count += 1;
                if error_count > MAX_RETRIES {
                    return Err(Error::Json(e));
                }
                tokio::time::sleep(backoff(error_count)).await;
                continue;
            }
        };

        if gql.data.as_ref().and_then(|d| d.video.as_ref()).and_then(|v| v.comments.as_ref()).and_then(|c| c.edges.as_ref()).is_none() {
            error_count += 1;
            if error_count > MAX_RETRIES {
                return Err(Error::Other("null comments.edges after retries".into()));
            }
            tokio::time::sleep(backoff(error_count)).await;
            continue;
        }

        let page = parse_comment_response(&response_text, video_created_at)?;
        let page_len = page.comments.len();
        let page_max_offset = page
            .comments
            .iter()
            .filter_map(|c| c.content_offset_seconds)
            .fold(trim_start, f64::max);

        for comment in page.comments {
            let offset = comment.content_offset_seconds.unwrap_or(0.0);
            if offset < trim_start {
                continue;
            }
            if let Some(end) = trim_end {
                if offset > end {
                    continue;
                }
            }
            all_comments.push(comment);
        }

        if let Some(ref progress) = on_progress {
            let latest = all_comments
                .last()
                .and_then(|c| c.content_offset_seconds)
                .unwrap_or(trim_start);
            let progress_offset = page_max_offset.max(latest);
            let range_end = trim_end
                .or(options.vod_length_seconds)
                .unwrap_or(progress_offset.max(trim_start + 1.0));
            let range = (range_end - trim_start).max(1.0);
            let pct = ((progress_offset - trim_start) / range * 100.0).clamp(0.0, 99.0);
            progress(pct);
        }

        is_first = false;

        if let Some(end) = trim_end {
            if page_max_offset >= end {
                break;
            }
        }

        if !page.has_next_page || page_len == 0 {
            break;
        }
        cursor = page.cursor;
        if cursor.is_none() {
            break;
        }
    }

    if let Some(ref progress) = on_progress {
        progress(100.0);
    }

    let mut root = ChatRoot {
        file_info: Some(FileInfo {
            version: Some(Version {
                major: 1,
                minor: 4,
                patch: 0,
            }),
            created_at: Some(Utc::now()),
            updated_at: Some(Utc::now()),
        }),
        streamer: Some(Streamer::default()),
        video: Some(Video {
            id: Some(video_id.clone()),
            start: Some(trim_start),
            end: trim_end,
            ..Default::default()
        }),
        comments: all_comments,
        ..Default::default()
    };

    upgrade_chat_json(&mut root);

    let json = serde_json::to_string_pretty(&root)?;
    if let Some(parent) = options.output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&options.output_path, json)?;

    Ok(root)
}

async fn post_gql(
    client: &reqwest::Client,
    options: &ChatFetchOptions,
    body: &serde_json::Value,
    oauth: Option<&str>,
) -> Result<String> {
    let mut req = client
        .post(&options.gql_base_url)
        .header("Client-ID", GQL_CLIENT_ID)
        .header("Content-Type", "application/json")
        .json(body);

    if let Some(auth) = authorization_header(oauth) {
        req = req.header("Authorization", auth);
    }

    let response = req.send().await.map_err(|e| Error::Other(e.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| Error::Other(e.to_string()))?;

    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(if oauth.is_some() {
            Error::InvalidOAuth {
                message: format!("GQL HTTP 401: {text}"),
            }
        } else {
            Error::Unauthorized {
                message: format!("GQL HTTP 401: {text}"),
            }
        });
    }

    if !status.is_success() {
        return Err(Error::Other(format!("GQL HTTP {status}: {text}")));
    }

    Ok(text)
}

fn backoff(attempt: u32) -> Duration {
    let ms = 100u64 * 2u64.pow(attempt.min(6) - 1);
    Duration::from_millis(ms.min(5000))
}
