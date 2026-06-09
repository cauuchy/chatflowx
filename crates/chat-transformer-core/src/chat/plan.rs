use serde::{Deserialize, Serialize};

use crate::chat::filter::comment_blocked_by_ng_words;
use crate::chat::layout::{lanes_overlap, CollisionPolicy, LaneInterval};
use crate::chat_log::Comment;
use crate::config::DEFAULT_FONT_COLOR;
use crate::emote::{build_comment_parts, comment_has_visible_content, EmoteRegistry};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutPlan {
    pub video_width: u32,
    pub video_height: u32,
    pub comments: Vec<ChatComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommentPart {
    Text { text: String },
    TwitchEmote { id: String },
    NamedEmote { name: String },
    Emoji { key: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatComment {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub parts: Vec<CommentPart>,
    pub color: String,
    pub offset_seconds: f64,
    pub expire_seconds: f64,
    pub lane_index: u32,
    pub lane_y: f64,
    pub width_px: f64,
    pub height_px: f64,
    pub speed_px_per_sec: f64,
}

#[derive(Debug, Clone)]
pub struct LayoutOptions {
    pub video_width: u32,
    pub video_height: u32,
    pub font_size_px: f64,
    pub comment_color: String,
    pub lane_height_px: f64,
    pub lane_count: u32,
    pub max_lanes: u32,
    pub scroll_speed_px_sec: f64,
    pub collision_policy: CollisionPolicy,
    /// 本文に含まれると描画しない文字列（小文字化済み、カンマ区切り入力をパースしたもの）。
    pub ng_words: Vec<String>,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            video_width: 1920,
            video_height: 1080,
            font_size_px: 50.0,
            comment_color: DEFAULT_FONT_COLOR.into(),
            lane_height_px: 40.0,
            lane_count: 0,
            max_lanes: 100,
            scroll_speed_px_sec: 180.0,
            collision_policy: CollisionPolicy::Skip,
            ng_words: Vec::new(),
        }
    }
}

pub fn lane_count(video_height: u32, lane_height_px: f64, max_lanes: u32) -> u32 {
    let auto = (video_height as f64 / lane_height_px).floor() as u32;
    auto.min(max_lanes).max(1)
}

pub fn estimate_text_width(text: &str, font_size_px: f64) -> f64 {
    text.chars()
        .map(|ch| {
            if ch.is_ascii() {
                font_size_px * 0.55
            } else {
                font_size_px * 1.0
            }
        })
        .sum()
}

pub fn part_width(
    part: &CommentPart,
    font_size_px: f64,
    registry: Option<&EmoteRegistry>,
) -> f64 {
    match part {
        CommentPart::Text { text } => estimate_text_width(text, font_size_px),
        CommentPart::TwitchEmote { id } => match registry {
            Some(registry) => registry
                .get_twitch(id)
                .map(|entry| registry.scaled_width(&entry, font_size_px))
                .unwrap_or(font_size_px),
            None => font_size_px,
        },
        CommentPart::NamedEmote { name } => match registry {
            Some(registry) => registry
                .get_named(name)
                .map(|entry| registry.scaled_width(&entry, font_size_px))
                .unwrap_or(font_size_px),
            None => font_size_px,
        },
        CommentPart::Emoji { .. } => font_size_px,
    }
}

pub fn parts_width(
    parts: &[CommentPart],
    font_size_px: f64,
    registry: Option<&EmoteRegistry>,
) -> f64 {
    parts
        .iter()
        .map(|part| part_width(part, font_size_px, registry))
        .sum()
}

fn parts_display_text(parts: &[CommentPart]) -> String {
    parts
        .iter()
        .map(|part| match part {
            CommentPart::Text { text } => text.as_str(),
            CommentPart::TwitchEmote { id } => id.as_str(),
            CommentPart::NamedEmote { name } => name.as_str(),
            CommentPart::Emoji { .. } => "",
        })
        .collect()
}

fn round_px(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn expire_seconds(offset: f64, width_px: f64, video_width: u32, speed: f64) -> f64 {
    let raw = offset + (video_width as f64 + width_px) / speed;
    (raw * 1_000_000.0).round() / 1_000_000.0
}

pub fn plan(
    comments: &[Comment],
    options: &LayoutOptions,
    emotes: Option<&EmoteRegistry>,
) -> LayoutPlan {
    let mut inputs: Vec<(usize, &Comment)> = comments
        .iter()
        .enumerate()
        .filter(|(_, c)| comment_has_visible_content(c))
        .filter(|(_, c)| !comment_blocked_by_ng_words(c, &options.ng_words))
        .collect();

    inputs.sort_by(|a, b| {
        let ao = a.1.content_offset_seconds.unwrap_or(0.0);
        let bo = b.1.content_offset_seconds.unwrap_or(0.0);
        ao.partial_cmp(&bo)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    let lanes = if options.lane_count == 0 {
        lane_count(options.video_height, options.lane_height_px, options.max_lanes)
    } else {
        options.lane_count.min(options.max_lanes).max(1)
    };

    let mut lane_occupancy: Vec<Vec<LaneInterval>> = vec![Vec::new(); lanes as usize];
    let mut planned = Vec::new();

    let empty_registry = EmoteRegistry::empty();
    let registry = emotes.unwrap_or(&empty_registry);

    for (_, comment) in inputs {
        let parts = build_comment_parts(comment, registry);
        if parts.is_empty() {
            continue;
        }
        let text = parts_display_text(&parts);
        let offset = comment.content_offset_seconds.unwrap_or(0.0);
        let width_px = round_px(parts_width(
            &parts,
            options.font_size_px,
            emotes,
        ));
        let expire = expire_seconds(
            offset,
            width_px,
            options.video_width,
            options.scroll_speed_px_sec,
        );

        let mut assigned_lane = None;
        for lane_idx in 0..lanes {
            let overlaps = lane_occupancy[lane_idx as usize]
                .iter()
                .any(|existing| {
                    lanes_overlap(
                        *existing,
                        LaneInterval {
                            offset,
                            expire,
                        },
                    )
                });
            if !overlaps {
                assigned_lane = Some(lane_idx);
                lane_occupancy[lane_idx as usize].push(LaneInterval { offset, expire });
                break;
            }
        }

        let Some(lane_index) = assigned_lane else {
            if options.collision_policy == CollisionPolicy::Skip {
                continue;
            }
            continue;
        };

        let lane_y = lane_index as f64 * options.lane_height_px + options.font_size_px;

        planned.push(ChatComment {
            id: comment.id.clone().unwrap_or_default(),
            text,
            parts,
            color: options.comment_color.clone(),
            offset_seconds: offset,
            expire_seconds: expire,
            lane_index,
            lane_y,
            width_px,
            height_px: options.font_size_px,
            speed_px_per_sec: options.scroll_speed_px_sec,
        });
    }

    LayoutPlan {
        video_width: options.video_width,
        video_height: options.video_height,
        comments: planned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_log::{Comment, Message};

    fn comment_at(offset: f64, body: &str) -> Comment {
        Comment {
            id: Some(format!("id-{offset}-{body}")),
            content_offset_seconds: Some(offset),
            message: Some(Message {
                body: Some(body.to_string()),
                user_color: Some("#FFFFFF".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn default_options() -> LayoutOptions {
        LayoutOptions {
            lane_count: 1,
            ..Default::default()
        }
    }

    #[test]
    fn lay_001_single_comment() {
        let comments = vec![comment_at(1.0, "hello")];
        let plan = plan(&comments, &default_options(), None);
        assert_eq!(plan.comments.len(), 1);
        assert_eq!(plan.comments[0].lane_index, 0);
        assert!(plan.comments[0].expire_seconds > plan.comments[0].offset_seconds);
    }

    #[test]
    fn lay_002_skip_on_single_lane() {
        let comments = vec![comment_at(1.0, "A"), comment_at(1.0, "B")];
        let plan = plan(&comments, &default_options(), None);
        assert_eq!(plan.comments.len(), 1);
    }

    #[test]
    fn lay_003_two_lanes() {
        let comments = vec![comment_at(1.0, "A"), comment_at(1.0, "B")];
        let mut options = default_options();
        options.lane_count = 2;
        let plan = plan(&comments, &options, None);
        assert_eq!(plan.comments.len(), 2);
        assert_ne!(
            plan.comments[0].lane_index,
            plan.comments[1].lane_index
        );
    }

    #[test]
    fn lay_004_reuse_lane_after_expire() {
        let long = comment_at(0.0, "AAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        let short = comment_at(20.0, "B");
        let plan = plan(&[long, short], &default_options(), None);
        assert_eq!(plan.comments.len(), 2);
        assert_eq!(plan.comments[0].lane_index, plan.comments[1].lane_index);
    }

    #[test]
    fn lay_007_auto_lane_count() {
        assert_eq!(lane_count(1080, 40.0, 100), 27);
    }

    #[test]
    fn lay_008_unsorted_input() {
        let comments = vec![comment_at(5.0, "late"), comment_at(1.0, "early")];
        let mut options = default_options();
        options.lane_count = 2;
        let plan = plan(&comments, &options, None);
        assert_eq!(plan.comments.len(), 2);
        assert!(plan.comments[0].offset_seconds <= plan.comments[1].offset_seconds);
    }

    #[test]
    fn lay_010_comment_color_from_options() {
        let comments = vec![comment_at(1.0, "hello")];
        let mut options = default_options();
        options.comment_color = "#00FF00".into();
        let plan = plan(&comments, &options, None);
        assert_eq!(plan.comments[0].color, "#00FF00");
    }

    #[test]
    fn lay_011_skip_ng_word_comments() {
        let comments = vec![
            comment_at(1.0, "hello"),
            comment_at(2.0, "contains SPAM here"),
            comment_at(100.0, "fine"),
        ];
        let mut options = default_options();
        options.ng_words = super::super::filter::parse_ng_words("spam");
        let plan = plan(&comments, &options, None);
        assert_eq!(plan.comments.len(), 2);
        assert!(plan
            .comments
            .iter()
            .all(|c| !c.text.to_lowercase().contains("spam")));
    }

    #[test]
    fn lay_009_skip_blank() {
        let comments = vec![
            comment_at(1.0, "   "),
            Comment {
                content_offset_seconds: Some(2.0),
                message: None,
                ..Default::default()
            },
            comment_at(3.0, "ok"),
        ];
        let plan = plan(&comments, &default_options(), None);
        assert_eq!(plan.comments.len(), 1);
        assert_eq!(plan.comments[0].text, "ok");
    }
}
