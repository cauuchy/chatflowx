use crate::error::{Error, Result};

/// Parse a Twitch VOD ID from a raw ID string or VOD URL.
pub fn parse_vod_id(input: &str) -> Result<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidVodInput {
            message: "empty input".into(),
        });
    }

    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return trimmed
            .parse::<u64>()
            .map_err(|_| Error::InvalidVodInput {
                message: format!("invalid numeric VOD id: {trimmed}"),
            });
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("/clip/") {
        return Err(Error::ClipNotSupported);
    }

    const MARKER: &str = "/videos/";
    if let Some(idx) = lower.find(MARKER) {
        let after = &trimmed[idx + MARKER.len()..];
        let id_part = after.split(&['?', '#', '/'][..]).next().unwrap_or("");
        if id_part.is_empty() || !id_part.chars().all(|c| c.is_ascii_digit()) {
            return Err(Error::InvalidVodInput {
                message: format!("could not parse VOD id from URL: {trimmed}"),
            });
        }
        return id_part.parse::<u64>().map_err(|_| Error::InvalidVodInput {
            message: format!("invalid VOD id in URL: {id_part}"),
        });
    }

    Err(Error::InvalidVodInput {
        message: format!("unsupported input: {trimmed}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_001_numeric_id() {
        assert_eq!(parse_vod_id("1234567890").unwrap(), 1_234_567_890);
    }

    #[test]
    fn url_002_full_url() {
        assert_eq!(
            parse_vod_id("https://www.twitch.tv/videos/1234567890").unwrap(),
            1_234_567_890
        );
    }

    #[test]
    fn url_003_url_with_query() {
        assert_eq!(
            parse_vod_id("https://twitch.tv/videos/123?t=1h").unwrap(),
            123
        );
    }

    #[test]
    fn url_004_clip_url_rejected() {
        let err = parse_vod_id("https://www.twitch.tv/clip/SomeClipName").unwrap_err();
        assert!(matches!(err, Error::ClipNotSupported));
    }

    #[test]
    fn url_005_empty_string() {
        assert!(parse_vod_id("").is_err());
        assert!(parse_vod_id("   ").is_err());
    }
}
