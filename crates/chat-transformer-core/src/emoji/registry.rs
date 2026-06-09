use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use reqwest::StatusCode;

use crate::chat_log::Comment;
use crate::emote::{EmoteEntry, EmoteRegistry};
use crate::emoji::split::split_text_to_parts;
use crate::error::Result;
const NOTO_EMOJI_CDN: &str =
    "https://cdn.jsdelivr.net/gh/googlefonts/noto-emoji@main/png/128";

#[derive(Debug, Default)]
pub struct EmojiRegistry {
    images: EmoteRegistry,
}

impl EmojiRegistry {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<Arc<EmoteEntry>> {
        self.images.get_named(key)
    }

    pub fn insert_for_test(&mut self, key: impl Into<String>, bytes: &[u8]) -> Result<()> {
        self.images.insert_named(key, bytes)
    }
}

pub fn collect_emoji_keys(comments: &[Comment]) -> HashSet<String> {
    let mut keys = HashSet::new();
    for comment in comments {
        let Some(message) = comment.message.as_ref() else {
            continue;
        };
        let texts = message_texts(message);
        for text in texts {
            for part in split_text_to_parts(&text) {
                if let crate::chat::CommentPart::Emoji { key } = part {
                    keys.insert(key);
                }
            }
        }
    }
    keys
}

fn message_texts(message: &crate::chat_log::Message) -> Vec<String> {
    if !message.fragments.is_empty() {
        message
            .fragments
            .iter()
            .filter_map(|fragment| fragment.text.clone())
            .filter(|text| !text.is_empty())
            .collect()
    } else {
        message
            .body
            .clone()
            .filter(|body| !body.is_empty())
            .into_iter()
            .collect()
    }
}

pub async fn load_emoji_registry(
    client: &reqwest::Client,
    cache_dir: impl AsRef<Path>,
    keys: HashSet<String>,
) -> Result<EmojiRegistry> {
    let cache_dir = cache_dir.as_ref();
    if keys.is_empty() {
        return Ok(EmojiRegistry::empty());
    }
    std::fs::create_dir_all(cache_dir)?;

    let mut images = EmoteRegistry::empty();
    for key in keys {
        if images.get_named(&key).is_some() {
            continue;
        }
        let cache_path = cache_file_path(cache_dir, &key);
        let bytes = if cache_path.exists() {
            std::fs::read(&cache_path)?
        } else {
            let Some(bytes) = fetch_noto_emoji_png(client, &key).await else {
                continue;
            };
            std::fs::write(&cache_path, &bytes)?;
            bytes
        };
        let _ = images.insert_named(key, &bytes);
    }

    Ok(EmojiRegistry { images })
}

fn cache_file_path(cache_dir: &Path, key: &str) -> std::path::PathBuf {
    cache_dir.join(format!("{key}.png"))
}

fn noto_asset_suffix(key: &str) -> String {
    key.split_whitespace()
        .map(|part| part.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_")
}

fn noto_png_url(key: &str) -> String {
    format!(
        "{NOTO_EMOJI_CDN}/emoji_u{}.png",
        noto_asset_suffix(key)
    )
}

async fn fetch_noto_emoji_png(client: &reqwest::Client, key: &str) -> Option<Vec<u8>> {
    let url = noto_png_url(key);
    let response = client.get(url).send().await.ok()?;
    if response.status() == StatusCode::NOT_FOUND {
        return None;
    }
    if !response.status().is_success() {
        return None;
    }
    response.bytes().await.ok().map(|bytes| bytes.to_vec())
}
