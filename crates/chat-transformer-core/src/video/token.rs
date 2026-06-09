use serde::Deserialize;

use crate::error::{Error, Result};
use crate::oauth::authorization_header;

const GQL_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

#[derive(Debug, Deserialize)]
struct PlaybackTokenResponse {
    data: Option<PlaybackTokenData>,
}

#[derive(Debug, Deserialize)]
struct PlaybackTokenData {
    #[serde(rename = "videoPlaybackAccessToken")]
    video_playback_access_token: Option<PlaybackAccessToken>,
}

#[derive(Debug, Deserialize)]
struct PlaybackAccessToken {
    value: String,
    signature: String,
}

pub async fn fetch_playback_token(
    client: &reqwest::Client,
    gql_base_url: &str,
    vod_id: u64,
    oauth: Option<&str>,
) -> Result<(String, String)> {
    fetch_playback_token_once(client, gql_base_url, vod_id, oauth).await
}

pub async fn probe_playback_oauth(
    client: &reqwest::Client,
    gql_base_url: &str,
    vod_id: u64,
    oauth: &str,
) -> Result<()> {
    fetch_playback_token_once(client, gql_base_url, vod_id, Some(oauth))
        .await
        .map(|_| ())
}

async fn fetch_playback_token_once(
    client: &reqwest::Client,
    gql_base_url: &str,
    vod_id: u64,
    oauth: Option<&str>,
) -> Result<(String, String)> {
    let body = serde_json::json!({
        "operationName": "PlaybackAccessToken_Template",
        "query": "query PlaybackAccessToken_Template($login: String!, $isLive: Boolean!, $vodID: ID!, $isVod: Boolean!, $playerType: String!) { streamPlaybackAccessToken(channelName: $login, params: {platform: \"web\", playerBackend: \"mediaplayer\", playerType: $playerType}) @include(if: $isLive) { value signature __typename } videoPlaybackAccessToken(id: $vodID, params: {platform: \"web\", playerBackend: \"mediaplayer\", playerType: $playerType}) @include(if: $isVod) { value signature __typename } }",
        "variables": {
            "isLive": false,
            "login": "",
            "isVod": true,
            "vodID": vod_id.to_string(),
            "playerType": "embed"
        }
    });

    let mut req = client
        .post(gql_base_url)
        .header("Client-ID", GQL_CLIENT_ID)
        .header("Content-Type", "application/json")
        .json(&body);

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

    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(if oauth.is_some() {
            Error::InvalidOAuth {
                message: "playback token GQL HTTP 401".into(),
            }
        } else {
            Error::Unauthorized {
                message: "playback token GQL HTTP 401".into(),
            }
        });
    }

    if !status.is_success() {
        return Err(Error::Other(format!("playback token GQL HTTP {status}")));
    }

    let parsed: PlaybackTokenResponse =
        serde_json::from_str(&text).map_err(|e| Error::Other(e.to_string()))?;
    let token = parsed
        .data
        .and_then(|d| d.video_playback_access_token)
        .ok_or_else(|| Error::Other("videoPlaybackAccessToken missing in GQL response".into()))?;

    Ok((token.value, token.signature))
}

pub fn build_master_playlist_url(
    playlist_base_url: &str,
    vod_id: u64,
    token: &str,
    signature: &str,
) -> String {
    format!(
        "{}/vod/{}.m3u8?sig={signature}&token={token}&allow_source=true&allow_audio_only=true&include_unavailable=true&platform=web&player_backend=mediaplayer&playlist_include_framerate=true&supported_codecs=av1,h265,h264",
        playlist_base_url.trim_end_matches('/'),
        vod_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vid_007_build_master_url_contains_token_and_sig() {
        let url = build_master_playlist_url(
            "https://usher.ttvnw.net",
            1234567890,
            "tok%26val",
            "sig+val",
        );
        assert!(url.contains("sig=sig+val"));
        assert!(url.contains("token=tok%26val"));
        assert!(url.contains("/vod/1234567890.m3u8"));
    }
}
