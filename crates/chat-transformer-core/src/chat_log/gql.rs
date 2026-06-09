use chrono::{DateTime, Utc};

use crate::chat_log::types::{Comment, Commenter, Fragment, Message, UserBadge};
use crate::error::{Error, Result};

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlCommentResponse {
    pub data: Option<GqlData>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlData {
    pub video: Option<GqlVideo>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlVideo {
    pub id: Option<String>,
    pub creator: Option<GqlCreator>,
    pub comments: Option<GqlComments>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlCreator {
    pub id: Option<String>,
    #[serde(rename = "channel")]
    pub channel: Option<GqlChannel>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlChannel {
    pub id: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlComments {
    pub edges: Option<Vec<GqlEdge>>,
    #[serde(rename = "pageInfo")]
    pub page_info: Option<GqlPageInfo>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlPageInfo {
    #[serde(rename = "hasNextPage")]
    pub has_next_page: Option<bool>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlEdge {
    pub cursor: Option<String>,
    pub node: Option<GqlCommentNode>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlCommentNode {
    pub id: Option<String>,
    #[serde(rename = "contentOffsetSeconds")]
    pub content_offset_seconds: Option<f64>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<DateTime<Utc>>,
    pub commenter: Option<GqlCommenter>,
    pub message: Option<GqlMessage>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlCommenter {
    pub id: Option<String>,
    pub login: Option<String>,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlMessage {
    pub fragments: Option<Vec<GqlFragment>>,
    #[serde(rename = "userBadges")]
    pub user_badges: Option<Vec<GqlBadge>>,
    #[serde(rename = "userColor")]
    pub user_color: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlFragment {
    pub text: Option<String>,
    pub emote: Option<GqlEmote>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlEmote {
    #[serde(rename = "emoteID")]
    pub emote_id: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct GqlBadge {
    #[serde(rename = "setID")]
    pub set_id: Option<String>,
    pub version: Option<String>,
}

pub fn parse_comment_response(
    json: &str,
    video_created_at: DateTime<Utc>,
) -> Result<ParsedCommentPage> {
    let response: GqlCommentResponse = serde_json::from_str(json)?;
    let video = response
        .data
        .and_then(|d| d.video)
        .ok_or_else(|| Error::Other("missing video in GQL response".into()))?;

    let comments_block = video
        .comments
        .as_ref()
        .ok_or_else(|| Error::Other("missing comments in GQL response".into()))?;

    let edges = comments_block.edges.as_deref().unwrap_or_default();
    let mut comments = Vec::with_capacity(edges.len());
    let mut last_cursor = None;

    for edge in edges {
        if let Some(cursor) = &edge.cursor {
            last_cursor = Some(cursor.clone());
        }
        let Some(node) = &edge.node else { continue };
        if let Some(comment) = convert_comment_node(&video, &node, video_created_at) {
            comments.push(comment);
        }
    }

    let has_next_page = comments_block
        .page_info
        .as_ref()
        .and_then(|p| p.has_next_page)
        .unwrap_or(false);

    Ok(ParsedCommentPage {
        comments,
        has_next_page,
        cursor: last_cursor,
    })
}

#[derive(Debug, Clone)]
pub struct ParsedCommentPage {
    pub comments: Vec<Comment>,
    pub has_next_page: bool,
    pub cursor: Option<String>,
}

fn convert_comment_node(
    video: &GqlVideo,
    node: &GqlCommentNode,
    video_created_at: DateTime<Utc>,
) -> Option<Comment> {
    let commenter = node.commenter.as_ref()?;
    let message_gql = node.message.as_ref()?;

    let created_at = node.created_at?;
    let adjusted_created_at = if created_at < video_created_at - chrono::Duration::minutes(5) {
        created_at
    } else {
        created_at
    };

    let mut body = String::new();
    let mut fragments = Vec::new();
    for fragment in message_gql.fragments.as_deref().unwrap_or_default() {
        if let Some(text) = &fragment.text {
            body.push_str(text);
            fragments.push(Fragment {
                text: Some(text.clone()),
                emoticon: fragment.emote.as_ref().and_then(|e| {
                    e.emote_id.as_ref().map(|id| {
                        serde_json::json!({ "emoticon_id": id })
                    })
                }),
            });
        }
    }

    let user_badges = message_gql
        .user_badges
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|b| UserBadge {
            id: b.set_id.clone(),
            version: b.version.clone(),
        })
        .collect();

    Some(Comment {
        id: node.id.clone(),
        created_at: Some(adjusted_created_at),
        channel_id: video
            .creator
            .as_ref()
            .and_then(|c| c.id.clone().or_else(|| c.channel.as_ref().and_then(|ch| ch.id.clone()))),
        content_type: Some("video".into()),
        content_id: video.id.clone(),
        content_offset_seconds: node.content_offset_seconds,
        commenter: Some(Commenter {
            display_name: commenter.display_name.clone().map(|s| s.trim().to_string()),
            id: commenter.id.clone(),
            name: commenter.login.clone(),
            ..Default::default()
        }),
        message: Some(Message {
            body: Some(body),
            bits_spent: Some(0),
            fragments,
            user_badges,
            user_color: message_gql.user_color.clone(),
            ..Default::default()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/chat")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn chat_001_parse_single_page() {
        let json = fixture("gql_page1.json");
        let page = parse_comment_response(&json, Utc::now()).unwrap();
        assert!(!page.comments.is_empty());
        let first = &page.comments[0];
        assert_eq!(first.content_offset_seconds, Some(60.0));
        assert_eq!(
            first.message.as_ref().unwrap().body.as_deref(),
            Some("hello world")
        );
    }

    #[test]
    fn chat_002_skip_null_commenter() {
        let json = fixture("gql_null_commenter.json");
        let page = parse_comment_response(&json, Utc::now()).unwrap();
        assert!(page.comments.is_empty());
    }
}
