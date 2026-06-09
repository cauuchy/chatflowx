use chat_transformer_core::url::parse_vod_id;
use reqwest::Client;
use serde::Deserialize;

use crate::commands::VodPreview;

const GQL_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

#[derive(Debug, Deserialize)]
struct GqlVideoResponse {
    data: Option<GqlVideoData>,
}

#[derive(Debug, Deserialize)]
struct GqlVideoData {
    video: Option<GqlVideo>,
}

#[derive(Debug, Deserialize)]
struct GqlVideo {
    title: Option<String>,
    #[serde(rename = "lengthSeconds")]
    length_seconds: Option<f64>,
    #[serde(rename = "previewThumbnailURL")]
    preview_thumbnail_url: Option<String>,
    owner: Option<GqlOwner>,
    game: Option<GqlGame>,
}

#[derive(Debug, Deserialize)]
struct GqlOwner {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GqlGame {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

pub async fn fetch_vod_preview(client: &Client, input: &str) -> Result<VodPreview, String> {
    let vod_id = parse_vod_id(input).map_err(|e| e.to_string())?;
    let body = serde_json::json!({
        "query": format!(
            "query {{ video(id: \"{vod_id}\") {{ title lengthSeconds previewThumbnailURL(width: 320, height: 180) owner {{ displayName login }} game {{ displayName }} }} }}"
        )
    });

    let response = client
        .post("https://gql.twitch.tv/gql")
        .header("Client-ID", GQL_CLIENT_ID)
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let text = response.text().await.map_err(|e| e.to_string())?;
    let parsed: GqlVideoResponse = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let video = parsed
        .data
        .and_then(|d| d.video)
        .ok_or_else(|| "VOD not found".to_string())?;

    Ok(VodPreview {
        vod_id,
        title: video.title,
        streamer: video.owner.and_then(|o| o.display_name),
        length_seconds: video.length_seconds,
        game: video.game.and_then(|g| g.display_name),
        thumbnail_url: video.preview_thumbnail_url,
    })
}
