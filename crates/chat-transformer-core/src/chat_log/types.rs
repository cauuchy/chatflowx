use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ChatRoot {
    #[serde(rename = "FileInfo", default)]
    pub file_info: Option<FileInfo>,
    #[serde(default)]
    pub streamer: Option<Streamer>,
    #[serde(default)]
    pub clipper: Option<serde_json::Value>,
    #[serde(default)]
    pub video: Option<Video>,
    #[serde(default)]
    pub comments: Vec<Comment>,
    #[serde(rename = "embeddedData", default)]
    pub embedded_data: Option<EmbeddedData>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FileInfo {
    #[serde(rename = "Version", default)]
    pub version: Option<Version>,
    #[serde(rename = "CreatedAt", default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(rename = "UpdatedAt", default)]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Version {
    #[serde(rename = "Major", default)]
    pub major: u32,
    #[serde(rename = "Minor", default)]
    pub minor: u32,
    #[serde(rename = "Patch", default)]
    pub patch: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Streamer {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default)]
    pub id: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Video {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "created_at", default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
    #[serde(default)]
    pub length: Option<f64>,
    #[serde(rename = "viewCount", default)]
    pub view_count: Option<u64>,
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub chapters: Vec<VideoChapter>,
    // deprecated fields kept for upgrade
    #[serde(default)]
    pub duration: Option<String>,
    #[serde(rename = "user_id", default)]
    pub user_id: Option<String>,
    #[serde(rename = "user_name", default)]
    pub user_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct VideoChapter {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "startMilliseconds", default)]
    pub start_milliseconds: Option<i64>,
    #[serde(rename = "lengthMilliseconds", default)]
    pub length_milliseconds: Option<i64>,
    #[serde(rename = "type", default)]
    pub chapter_type: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Comment {
    #[serde(rename = "_id", default)]
    pub id: Option<String>,
    #[serde(rename = "created_at", default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(rename = "channel_id", default)]
    pub channel_id: Option<String>,
    #[serde(rename = "content_type", default)]
    pub content_type: Option<String>,
    #[serde(rename = "content_id", default)]
    pub content_id: Option<String>,
    #[serde(rename = "content_offset_seconds", default)]
    pub content_offset_seconds: Option<f64>,
    #[serde(default)]
    pub commenter: Option<Commenter>,
    #[serde(default)]
    pub message: Option<Message>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Commenter {
    #[serde(rename = "display_name", default)]
    pub display_name: Option<String>,
    #[serde(rename = "_id", default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub logo: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Message {
    #[serde(default)]
    pub body: Option<String>,
    #[serde(rename = "bits_spent", default)]
    pub bits_spent: Option<u32>,
    #[serde(default)]
    pub fragments: Vec<Fragment>,
    #[serde(rename = "user_badges", default)]
    pub user_badges: Vec<UserBadge>,
    #[serde(rename = "user_color", default)]
    pub user_color: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Fragment {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub emoticon: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UserBadge {
    #[serde(rename = "_id", default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EmbeddedData {
    #[serde(rename = "thirdParty", default)]
    pub third_party: Vec<serde_json::Value>,
    #[serde(rename = "firstParty", default)]
    pub first_party: Vec<serde_json::Value>,
    #[serde(rename = "twitchBadges", default)]
    pub twitch_badges: Vec<serde_json::Value>,
    #[serde(rename = "twitchBits", default)]
    pub twitch_bits: Vec<serde_json::Value>,
}
