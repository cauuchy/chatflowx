use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::process::command;
use std::sync::Arc;

use crate::config::detect_ffmpeg;
use crate::error::{Error, Result};
use crate::oauth::authorization_header;
use crate::video::m3u8::{
    parse_qualities, parse_segment_playlist, resolve_quality, MediaPlaylist, MediaSegment,
};
use crate::video::token::{build_master_playlist_url, fetch_playback_token};

#[derive(Debug, Clone)]
pub struct VideoFetchOptions {
    pub vod_id: u64,
    pub output_path: PathBuf,
    pub gql_base_url: String,
    pub playlist_base_url: String,
    pub quality: String,
    pub trim_start: Option<f64>,
    pub trim_end: Option<f64>,
    pub oauth: Option<String>,
    pub ffmpeg_path: Option<PathBuf>,
}

impl Default for VideoFetchOptions {
    fn default() -> Self {
        Self {
            vod_id: 0,
            output_path: PathBuf::from("video.mp4"),
            gql_base_url: "https://gql.twitch.tv/gql".into(),
            playlist_base_url: "https://usher.ttvnw.net".into(),
            quality: "best".into(),
            trim_start: None,
            trim_end: None,
            oauth: None,
            ffmpeg_path: None,
        }
    }
}

pub type VideoProgressFn = Arc<dyn Fn(f64) + Send + Sync>;

struct ConcatEntry {
    filename: String,
    duration: f64,
}

pub async fn fetch_playlist(
    client: &reqwest::Client,
    playlist_url: &str,
    oauth: Option<&str>,
) -> Result<String> {
    let mut req = client.get(playlist_url);
    if let Some(auth) = authorization_header(oauth) {
        req = req.header("Authorization", auth);
    }
    let response = req
        .send()
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| Error::Other(e.to_string()))?;

    if text.contains("vod_manifest_restricted") || text.contains("unauthorized_entitlements") {
        return Err(Error::Unauthorized {
            message: "vod_manifest_restricted".into(),
        });
    }

    if status == reqwest::StatusCode::FORBIDDEN {
        return Err(Error::Unauthorized {
            message: "playlist HTTP 403 — 設定で OAuth トークンが必要な場合があります".into(),
        });
    }

    if !status.is_success() {
        return Err(Error::Other(format!("playlist HTTP {status}")));
    }

    Ok(text)
}

pub async fn fetch(
    client: &reqwest::Client,
    options: VideoFetchOptions,
    on_progress: Option<VideoProgressFn>,
) -> Result<PathBuf> {
    let (playback_token, signature) = fetch_playback_token(
        client,
        &options.gql_base_url,
        options.vod_id,
        options.oauth.as_deref(),
    )
    .await?;

    let master_url = build_master_playlist_url(
        &options.playlist_base_url,
        options.vod_id,
        &playback_token,
        &signature,
    );

    let master_text = fetch_playlist(client, &master_url, options.oauth.as_deref()).await?;
    let base_url = master_url.rsplit_once('/').map(|(b, _)| b).unwrap_or(&master_url);
    let base_url = format!("{base_url}/");

    let qualities = parse_qualities(&master_text, &base_url)?;
    let selected = resolve_quality(&qualities, &options.quality)?;

    let media_text = fetch_playlist(client, &selected.path, options.oauth.as_deref()).await?;
    let media_base = selected
        .path
        .rsplit_once('/')
        .map(|(b, _)| format!("{b}/"))
        .unwrap_or_else(|| base_url.clone());
    let playlist = parse_segment_playlist(&media_text, &media_base)?;

    let (segments, expected_duration) = trim_segments(&playlist, options.trim_start, options.trim_end);

    if segments.is_empty() {
        return Err(Error::Other("no segments in trim range".into()));
    }

    if let Some(parent) = options.output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let parts_dir = options
        .output_path
        .parent()
        .map(|p| p.join("video_parts"))
        .unwrap_or_else(|| PathBuf::from("video_parts"));
    std::fs::create_dir_all(&parts_dir)?;

    let header_bytes = if let Some(init_uri) = &playlist.init_map_uri {
        Some(
            download_bytes(client, init_uri, options.oauth.as_deref())
                .await?,
        )
    } else {
        None
    };

    let extension = segment_extension(&segments[0].uri);
    let stream_ids = stream_ids_for_extension(extension);

    let total = segments.len();
    let mut concat_entries = Vec::with_capacity(total);
    for (idx, segment) in segments.iter().enumerate() {
        let filename = format!("{idx:04}.{extension}");
        let part_path = parts_dir.join(&filename);
        write_segment_file(
            client,
            &segment.uri,
            &part_path,
            header_bytes.as_deref(),
            options.oauth.as_deref(),
        )
        .await?;
        concat_entries.push(ConcatEntry {
            filename,
            duration: segment.duration,
        });

        if let Some(ref progress) = on_progress {
            let pct = ((idx + 1) as f64 / total as f64) * 100.0;
            progress(pct);
        }
    }

    let concat_list_path = parts_dir.join("concat.txt");
    write_ffconcat_list(&concat_list_path, &concat_entries, stream_ids)?;

    let ffmpeg = options
        .ffmpeg_path
        .clone()
        .or_else(detect_ffmpeg)
        .ok_or_else(|| Error::Ffmpeg {
            message: "ffmpeg not found (vendor/ffmpeg または設定を確認)".into(),
        })?;

    concat_parts_to_mp4(&ffmpeg, &concat_list_path, &parts_dir, &options.output_path)?;

    if let Some(expected) = expected_duration {
        let _ = expected;
    }

    Ok(options.output_path)
}

async fn download_bytes(
    client: &reqwest::Client,
    uri: &str,
    oauth: Option<&str>,
) -> Result<Vec<u8>> {
    let mut req = client.get(uri);
    if let Some(auth) = authorization_header(oauth) {
        req = req.header("Authorization", auth);
    }
    let response = req
        .send()
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    if !response.status().is_success() {
        return Err(Error::Other(format!(
            "segment HTTP {}",
            response.status()
        )));
    }
    response
        .bytes()
        .await
        .map_err(|e| Error::Other(e.to_string()))
        .map(|b| b.to_vec())
}

async fn write_segment_file(
    client: &reqwest::Client,
    uri: &str,
    dest: &Path,
    header: Option<&[u8]>,
    oauth: Option<&str>,
) -> Result<()> {
    let segment_bytes = download_bytes(client, uri, oauth).await?;
    if let Some(header) = header {
        let mut file = Vec::with_capacity(header.len() + segment_bytes.len());
        file.extend_from_slice(header);
        file.extend_from_slice(&segment_bytes);
        std::fs::write(dest, file)?;
    } else {
        std::fs::write(dest, segment_bytes)?;
    }
    Ok(())
}

fn segment_extension(uri: &str) -> &'static str {
    let path = uri.split('?').next().unwrap_or(uri);
    match Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("ts")
    {
        "m4s" | "mp4" => "mp4",
        _ => "ts",
    }
}

fn stream_ids_for_extension(ext: &str) -> &'static [&'static str] {
    match ext {
        "mp4" | "m4s" => &["0x1", "0x2"],
        _ => &["0x100", "0x101", "0x102"],
    }
}

fn write_ffconcat_list(
    list_path: &Path,
    entries: &[ConcatEntry],
    stream_ids: &[&str],
) -> Result<()> {
    let mut file = std::fs::File::create(list_path)?;
    writeln!(file, "ffconcat version 1.0")?;
    for entry in entries {
        let escaped = entry.filename.replace('\'', "'\\''");
        writeln!(file, "file '{escaped}'")?;
        for id in stream_ids {
            writeln!(file, "stream")?;
            writeln!(file, "exact_stream_id {id}")?;
        }
        writeln!(file, "duration {:.6}", entry.duration)?;
    }
    Ok(())
}

pub fn concat_parts_to_mp4(
    ffmpeg: &Path,
    concat_list: &Path,
    parts_dir: &Path,
    mp4_path: &Path,
) -> Result<()> {
    let concat = concat_list
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::Ffmpeg {
            message: "invalid concat list path".into(),
        })?;
    let out = mp4_path
        .to_str()
        .ok_or_else(|| Error::Ffmpeg {
            message: "invalid mp4 path".into(),
        })?;

    let max_probe = i32::MAX.to_string();
    let copy_args = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-avoid_negative_ts",
        "make_zero",
        "-analyzeduration",
        &max_probe,
        "-probesize",
        &max_probe,
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        concat,
        "-c",
        "copy",
        "-bsf:a",
        "aac_adtstoasc",
        "-movflags",
        "+faststart",
        out,
    ];

    let status = command(ffmpeg)
        .current_dir(parts_dir)
        .args(copy_args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    if status.success() {
        return Ok(());
    }

    let status = command(ffmpeg)
        .current_dir(parts_dir)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-avoid_negative_ts",
            "make_zero",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            concat,
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            out,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    if status.success() {
        return Ok(());
    }

    Err(Error::Ffmpeg {
        message: format!("failed to concat segments to MP4 (exit {status})"),
    })
}

fn trim_segments(
    playlist: &MediaPlaylist,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
) -> (Vec<MediaSegment>, Option<f64>) {
    let start = trim_start.unwrap_or(0.0);
    let end = trim_end.unwrap_or(playlist.total_duration);
    let expected = (end - start).max(0.0);

    let mut elapsed = 0.0;
    let mut selected = Vec::new();

    for segment in &playlist.segments {
        let seg_start = elapsed;
        let seg_end = elapsed + segment.duration;
        elapsed = seg_end;

        if seg_end <= start || seg_start >= end {
            continue;
        }
        selected.push(segment.clone());
    }

    (selected, Some(expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn vid_009_stream_ids_for_ts_and_mp4() {
        assert_eq!(stream_ids_for_extension("ts").len(), 3);
        assert_eq!(stream_ids_for_extension("mp4").len(), 2);
    }

    #[tokio::test]
    async fn vid_003_restricted_manifest() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_string("vod_manifest_restricted"),
            )
            .mount(&server)
            .await;

        let err = fetch_playlist(&reqwest::Client::new(), &server.uri(), None)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Unauthorized { .. }));
    }
}
