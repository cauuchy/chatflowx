use regex::Regex;

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct QualityVariant {
    pub name: String,
    pub bandwidth: u64,
    pub width: u32,
    pub height: u32,
    pub framerate: f64,
    pub path: String,
    pub is_source: bool,
    pub is_audio_only: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaSegment {
    pub uri: String,
    pub duration: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlaylist {
    pub segments: Vec<MediaSegment>,
    pub total_duration: f64,
    /// `#EXT-X-MAP` の URI（fMP4 / CMAF の初期化セグメント）
    pub init_map_uri: Option<String>,
}

pub fn parse_qualities(master_text: &str, base_url: &str) -> Result<Vec<QualityVariant>> {
    let mut variants = Vec::new();
    let lines: Vec<&str> = master_text.lines().map(str::trim).collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("#EXT-X-STREAM-INF:") {
            let attrs = parse_attrs(line);
            let bandwidth = attrs
                .get("BANDWIDTH")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let resolution = attrs
                .get("RESOLUTION")
                .map(|s| s.as_str())
                .unwrap_or("0x0");
            let (width, height) = parse_resolution(resolution);
            let framerate = attrs
                .get("FRAME-RATE")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0);
            let video_name = attrs.get("VIDEO").cloned().unwrap_or_default();
            i += 1;
            if i >= lines.len() {
                break;
            }
            let path = resolve_url(base_url, lines[i]);
            let name = if !video_name.is_empty() {
                video_name.clone()
            } else {
                format!("{height}p{}", round_framerate(framerate))
            };
            let lower = name.to_ascii_lowercase();
            variants.push(QualityVariant {
                is_source: lower.contains("source") || lower == "chunked",
                is_audio_only: lower.contains("audio"),
                name,
                bandwidth,
                width,
                height,
                framerate,
                path,
            });
        }
        i += 1;
    }

    variants.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then(b.framerate.partial_cmp(&a.framerate).unwrap_or(std::cmp::Ordering::Equal))
            .then(b.bandwidth.cmp(&a.bandwidth))
    });

    Ok(variants)
}

pub fn resolve_quality<'a>(
    variants: &'a [QualityVariant],
    quality: &str,
) -> Result<&'a QualityVariant> {
    let q = quality.trim();
    if q.is_empty() || matches!(q.to_ascii_lowercase().as_str(), "best" | "source" | "chunked") {
        return variants
            .iter()
            .find(|v| !v.is_audio_only)
            .ok_or_else(|| Error::Other("no video qualities available".into()));
    }

    if q.eq_ignore_ascii_case("worst") {
        return variants
            .iter()
            .filter(|v| !v.is_audio_only && !v.is_source)
            .next()
            .or_else(|| variants.first())
            .ok_or_else(|| Error::Other("no qualities available".into()));
    }

    if q.eq_ignore_ascii_case("audio") {
        return variants
            .iter()
            .find(|v| v.is_audio_only)
            .or_else(|| variants.last())
            .ok_or_else(|| Error::Other("no audio quality available".into()));
    }

    for variant in variants {
        if variant.name.eq_ignore_ascii_case(q) {
            return Ok(variant);
        }
    }

    let re = Regex::new(
        r"(?i)(?:^|\s)(?:(?<width>\d{3,4})x)?(?<height>\d{3,4})p?(?<framerate>\d{1,3})?(?:$|\s)",
    )
    .unwrap();
    if let Some(caps) = re.captures(q) {
        let desired_height: Option<u32> = caps.name("height").and_then(|m| m.as_str().parse().ok());
        let desired_width: Option<u32> = caps.name("width").and_then(|m| m.as_str().parse().ok());
        let desired_fps: Option<u32> = caps
            .name("framerate")
            .and_then(|m| m.as_str().parse().ok());

        let matches: Vec<&QualityVariant> = variants
            .iter()
            .filter(|v| !v.is_audio_only)
            .filter(|v| desired_height.is_none_or(|h| v.height == h))
            .filter(|v| desired_width.is_none_or(|w| v.width == w))
            .filter(|v| {
                desired_fps.is_none_or(|fps| (v.framerate.round() as u32).abs_diff(fps) <= 2)
            })
            .collect();

        if matches.len() == 1 {
            return Ok(matches[0]);
        }
        if matches.len() > 1 && desired_fps.is_none() {
            if let Some(found) = matches.iter().find(|v| (v.framerate.round() as i32 - 30).abs() <= 2) {
                return Ok(found);
            }
            return Ok(matches[matches.len() - 1]);
        }
    }

    variants
        .iter()
        .find(|v| !v.is_audio_only)
        .ok_or_else(|| Error::Other(format!("unknown quality: {quality}")))
}

pub fn parse_segment_playlist(text: &str, base_url: &str) -> Result<MediaPlaylist> {
    let mut segments = Vec::new();
    let mut pending_duration = 0.0f64;
    let mut init_map_uri = None;

    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let number = rest.split(',').next().unwrap_or(rest);
            pending_duration = number.parse().unwrap_or(0.0);
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attrs(rest);
            if let Some(uri) = attrs.get("URI") {
                init_map_uri = Some(resolve_url(base_url, uri));
            }
        } else if !line.is_empty() && !line.starts_with('#') {
            segments.push(MediaSegment {
                uri: resolve_url(base_url, line),
                duration: pending_duration,
            });
            pending_duration = 0.0;
        }
    }

    let total_duration: f64 = segments.iter().map(|s| s.duration).sum();
    Ok(MediaPlaylist {
        segments,
        total_duration,
        init_map_uri,
    })
}

fn parse_attrs(line: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let payload = line.split_once(':').map(|(_, rest)| rest).unwrap_or(line);
    for part in payload.split(',') {
        if let Some((k, v)) = part.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
        }
    }
    map
}

fn parse_resolution(value: &str) -> (u32, u32) {
    let mut parts = value.split('x');
    let w = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let h = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (w, h)
}

fn round_framerate(fr: f64) -> u32 {
    if fr <= 0.0 {
        0
    } else {
        (fr.round() / 10.0).round() as u32 * 10
    }
}

fn resolve_url(base: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_string();
    }
    let base = if base.ends_with('/') {
        base.to_string()
    } else {
        format!("{base}/")
    };
    format!("{base}{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/m3u8")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn vid_001_parse_qualities() {
        let master = fixture("master.m3u8");
        let qualities = parse_qualities(&master, "http://mock.test/vod/").unwrap();
        assert!(!qualities.is_empty());
        let best = resolve_quality(&qualities, "best").unwrap();
        assert!(!best.is_audio_only);
    }

    #[test]
    fn vid_009_parse_init_map() {
        let text = r#"#EXTM3U
#EXT-X-VERSION:6
#EXT-X-TARGETDURATION:10
#EXT-X-MAP:URI="init.mp4"
#EXTINF:10.0,
chunk0.m4s
#EXT-X-ENDLIST
"#;
        let playlist = parse_segment_playlist(text, "http://mock.test/vod/").unwrap();
        assert_eq!(
            playlist.init_map_uri.as_deref(),
            Some("http://mock.test/vod/init.mp4")
        );
        assert_eq!(playlist.segments.len(), 1);
        assert!(playlist.segments[0].uri.ends_with("chunk0.m4s"));
    }

    #[test]
    fn vid_002_resolve_720p60() {
        let master = fixture("master.m3u8");
        let qualities = parse_qualities(&master, "http://mock.test/vod/").unwrap();
        let q = resolve_quality(&qualities, "720p60").unwrap();
        assert_eq!(q.height, 720);
        assert!((q.framerate - 60.0).abs() < 2.0);
    }
}
