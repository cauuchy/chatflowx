use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chat_transformer_core::config::detect_ffmpeg;
use chat_transformer_core::error::Error;
use chat_transformer_core::video::probe_playback_oauth;
use chat_transformer_core::video::{
    fetch_playlist, fetch_video, parse_segment_playlist, VideoFetchOptions,
};
use wiremock::matchers::{header_exists, method, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/m3u8")
            .join(name),
    )
    .unwrap()
}

fn video_fixture(name: &str) -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/video")
            .join(name),
    )
    .unwrap()
}

fn minimal_ts_bytes() -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/video/minimal.ts"),
    )
    .unwrap()
}

fn ffmpeg_or_skip() -> Option<PathBuf> {
    detect_ffmpeg()
}

async fn mount_video_mocks(server: &MockServer, include_default_gql: bool) {
    let master = fixture("master.m3u8");
    let segments = fixture("segments.m3u8");

    if include_default_gql {
        let playback_token = video_fixture("playback_token.json");
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_string(playback_token))
            .mount(server)
            .await;
    }

    Mock::given(method("GET"))
        .and(path_regex(r"/vod/\d+\.m3u8"))
        .respond_with(ResponseTemplate::new(200).set_body_string(master))
        .mount(server)
        .await;

    Mock::given(method("GET"))
        .and(path_regex(r"/vod/720p60/playlist\.m3u8"))
        .respond_with(ResponseTemplate::new(200).set_body_string(segments))
        .mount(server)
        .await;

    let segment = minimal_ts_bytes();
    for i in 0..12 {
        Mock::given(method("GET"))
            .and(path_regex(&format!(r"/vod/720p60/seg{i}\.ts")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(segment.clone()))
            .mount(server)
            .await;
    }
}

#[tokio::test]
async fn vid_003_restricted_playlist_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path_regex(r"/vod/restricted\.m3u8"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string("vod_manifest_restricted"),
        )
        .mount(&server)
        .await;

    let err = fetch_playlist(
        &reqwest::Client::new(),
        &format!("{}/vod/restricted.m3u8", server.uri()),
        None,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, Error::Unauthorized { .. }));
}

#[tokio::test]
async fn vid_003b_playlist_http_403_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path_regex(r"/vod/\d+\.m3u8"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;

    let err = fetch_playlist(
        &reqwest::Client::new(),
        &format!("{}/vod/123.m3u8?sig=x&token=y", server.uri()),
        None,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, Error::Unauthorized { .. }));
}

#[tokio::test]
async fn vid_008_invalid_oauth_returns_invalid_oauth_error() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(header_exists("Authorization"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let err = probe_playback_oauth(
        &reqwest::Client::new(),
        &server.uri(),
        123,
        "invalid-token",
    )
    .await
    .unwrap_err();

    assert!(matches!(err, Error::InvalidOAuth { .. }));
}

#[tokio::test]
async fn vid_004_fetch_writes_video_file() {
    let Some(ffmpeg) = ffmpeg_or_skip() else {
        eprintln!("skipping vid_004: ffmpeg not found");
        return;
    };

    let server = MockServer::start().await;
    mount_video_mocks(&server, true).await;

    let output = std::env::temp_dir().join("chatflowx_vid_004.mp4");
    let path = fetch_video(
        &reqwest::Client::new(),
        VideoFetchOptions {
            vod_id: 123,
            output_path: output.clone(),
            gql_base_url: server.uri(),
            playlist_base_url: server.uri(),
            quality: "720p60".into(),
            ffmpeg_path: Some(ffmpeg),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();

    assert!(path.exists());
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
    let _ = std::fs::remove_file(output);
}

#[tokio::test]
async fn vid_005_progress_updates() {
    let Some(ffmpeg) = ffmpeg_or_skip() else {
        eprintln!("skipping vid_005: ffmpeg not found");
        return;
    };

    let server = MockServer::start().await;
    mount_video_mocks(&server, true).await;

    let samples = Arc::new(Mutex::new(Vec::<f64>::new()));
    let samples_cb = samples.clone();
    let progress = Arc::new(move |pct: f64| {
        samples_cb.lock().unwrap().push(pct);
    });

    let output = std::env::temp_dir().join("chatflowx_vid_005.mp4");
    fetch_video(
        &reqwest::Client::new(),
        VideoFetchOptions {
            vod_id: 123,
            output_path: output.clone(),
            gql_base_url: server.uri(),
            playlist_base_url: server.uri(),
            quality: "720p60".into(),
            ffmpeg_path: Some(ffmpeg),
            ..Default::default()
        },
        Some(progress),
    )
    .await
    .unwrap();

    let values = samples.lock().unwrap().clone();
    assert!(!values.is_empty());
    assert!(*values.last().unwrap() >= 99.0);
    let _ = std::fs::remove_file(output);
}

#[tokio::test]
async fn vid_006_trim_selects_expected_duration() {
    let Some(ffmpeg) = ffmpeg_or_skip() else {
        eprintln!("skipping vid_006: ffmpeg not found");
        return;
    };

    let server = MockServer::start().await;
    mount_video_mocks(&server, true).await;

    let segments = fixture("segments.m3u8");
    let playlist = parse_segment_playlist(&segments, "http://mock/vod/720p60/").unwrap();
    assert!((playlist.total_duration - 120.0).abs() < f64::EPSILON);

    let output = std::env::temp_dir().join("chatflowx_vid_006.mp4");
    fetch_video(
        &reqwest::Client::new(),
        VideoFetchOptions {
            vod_id: 123,
            output_path: output.clone(),
            gql_base_url: server.uri(),
            playlist_base_url: server.uri(),
            quality: "720p60".into(),
            trim_start: Some(60.0),
            trim_end: Some(120.0),
            ffmpeg_path: Some(ffmpeg),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();

    let bytes = std::fs::read(&output).unwrap();
    assert!(bytes.windows(4).any(|w| w == b"ftyp"), "output should be a valid MP4");
    let _ = std::fs::remove_file(output);
}
