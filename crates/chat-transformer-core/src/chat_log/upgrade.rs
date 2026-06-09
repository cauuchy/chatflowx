use chrono::{TimeZone, Utc};

use crate::chat_log::types::{ChatRoot, Streamer, Video};

const MAX_STREAM_LENGTH: f64 = 172_800.0;

pub fn upgrade_chat_json(root: &mut ChatRoot) {
    upgrade_video(root);
    upgrade_streamer(root);
    cleanup_deprecated_video_fields(root);
    normalize_avatars(root);
}

fn upgrade_video(root: &mut ChatRoot) {
    let first = root.comments.first();
    let last = root.comments.last();

    if root.video.is_none() {
        let start = first
            .and_then(|c| c.content_offset_seconds)
            .map(f64::floor)
            .unwrap_or(0.0);
        let end = last
            .and_then(|c| c.content_offset_seconds)
            .map(f64::ceil)
            .unwrap_or(MAX_STREAM_LENGTH);
        root.video = Some(Video {
            start: Some(start),
            end: Some(end),
            ..Default::default()
        });
    }

    if let Some(video) = &mut root.video {
        if video.id.is_none() {
            video.id = first.and_then(|c| c.content_id.clone());
        }
        if video.created_at.is_none() || video.created_at == Some(Utc.timestamp_opt(0, 0).unwrap()) {
            if let (Some(first), Some(created)) = (first, first.and_then(|c| c.created_at)) {
                let offset = first.content_offset_seconds.unwrap_or(0.0);
                let secs = offset as i64;
                let nsecs = ((offset.fract()) * 1_000_000_000.0) as u32;
                video.created_at = created
                    .checked_sub_signed(chrono::Duration::seconds(secs))
                    .and_then(|dt| dt.checked_sub_signed(chrono::Duration::nanoseconds(nsecs as i64)));
            }
        }
    }
}

fn upgrade_streamer(root: &mut ChatRoot) {
    if root.streamer.is_some() {
        return;
    }

    let broadcaster = root.comments.iter().find(|c| {
        c.message
            .as_ref()
            .map(|m| {
                m.user_badges
                    .iter()
                    .any(|b| b.id.as_deref() == Some("broadcaster"))
            })
            .unwrap_or(false)
    });

    let first = root.comments.first();
    let video = root.video.as_ref();

    let id = video
        .and_then(|v| v.user_id.as_ref())
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| {
            first
                .and_then(|c| c.channel_id.as_ref())
                .and_then(|s| s.parse::<u64>().ok())
        })
        .or_else(|| {
            broadcaster
                .and_then(|c| c.commenter.as_ref())
                .and_then(|c| c.id.as_ref())
                .and_then(|s| s.parse::<u64>().ok())
        })
        .unwrap_or(0);

    let name = video
        .and_then(|v| v.user_name.clone())
        .or_else(|| {
            broadcaster
                .and_then(|c| c.commenter.as_ref())
                .and_then(|c| c.display_name.clone())
        });

    let login = broadcaster
        .and_then(|c| c.commenter.as_ref())
        .and_then(|c| c.name.clone());

    root.streamer = Some(Streamer {
        name,
        login,
        id: Some(id),
    });
}

fn cleanup_deprecated_video_fields(root: &mut ChatRoot) {
    let Some(video) = &mut root.video else {
        return;
    };

    video.user_name = None;
    video.user_id = None;

    if let Some(duration) = video.duration.take() {
        let length = parse_url_timecode(&duration).unwrap_or(MAX_STREAM_LENGTH);
        video.length = Some(length);
        video.end = Some(length);
    }
}

fn parse_url_timecode(input: &str) -> Option<f64> {
    let s = input.trim_start_matches("?t=").trim_start_matches("t=");
    let re = regex::Regex::new(r"(?i)(\d+)([hms])").ok()?;
    let mut total = 0.0;
    for cap in re.captures_iter(s) {
        let n: f64 = cap.get(1)?.as_str().parse().ok()?;
        match cap.get(2)?.as_str().to_ascii_lowercase().as_str() {
            "h" => total += n * 3600.0,
            "m" => total += n * 60.0,
            "s" => total += n,
            _ => {}
        }
    }
    if total > 0.0 {
        Some(total)
    } else {
        None
    }
}

fn normalize_avatars(root: &mut ChatRoot) {
    for comment in &mut root.comments {
        if let Some(commenter) = &mut comment.commenter {
            if let Some(logo) = &mut commenter.logo {
                *logo = logo.replace("300x300", "70x70");
            }
        }
    }
}
