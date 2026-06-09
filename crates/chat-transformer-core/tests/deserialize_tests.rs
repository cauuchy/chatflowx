use std::path::PathBuf;

use chat_transformer_core::chat_log::{deserialize, DeserializeOptions};
use chat_transformer_core::error::Error;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Write;

fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(path)
}

#[test]
fn des_001_minimal_json() {
    let root = deserialize(
        fixture("chat/minimal.json"),
        DeserializeOptions::default(),
    )
    .unwrap();
    assert!(!root.comments.is_empty());
    assert_eq!(root.video.as_ref().unwrap().id.as_deref(), Some("999"));
    assert_eq!(root.streamer.as_ref().unwrap().name.as_deref(), Some("TestStreamer"));
}

#[test]
fn des_002_gzip_json() {
    let plain = std::fs::read(fixture("chat/minimal.json")).unwrap();
    let gz_path = std::env::temp_dir().join("chatflowx_minimal.json.gz");
    {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&plain).unwrap();
        let compressed = enc.finish().unwrap();
        std::fs::write(&gz_path, compressed).unwrap();
    }

    let root = deserialize(&gz_path, DeserializeOptions::default()).unwrap();
    assert!(!root.comments.is_empty());
    let _ = std::fs::remove_file(gz_path);
}

#[test]
fn des_003_legacy_no_video() {
    let root = deserialize(
        fixture("chat/legacy_no_video.json"),
        DeserializeOptions::default(),
    )
    .unwrap();
    let video = root.video.unwrap();
    assert!((video.start.unwrap() - 10.0).abs() < f64::EPSILON);
    assert!((video.end.unwrap() - 301.0).abs() < 1.0);
}

#[test]
fn des_004_missing_file() {
    let err = deserialize(
        fixture("chat/does_not_exist.json"),
        DeserializeOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(err, Error::FileNotFound { .. }));
}

#[test]
fn des_005_trim_filter() {
    let root = deserialize(
        fixture("chat/minimal.json"),
        DeserializeOptions {
            trim_start: Some(2.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(root
        .comments
        .iter()
        .all(|c| c.content_offset_seconds.unwrap_or(0.0) >= 2.0));
}

#[test]
#[ignore = "requires TwitchDownloader chats.json sample"]
fn des_006_real_sample() {
    let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("chats.json");
    if !sample.exists() {
        return;
    }
    let root = deserialize(sample, DeserializeOptions::default()).unwrap();
    assert!(!root.comments.is_empty());
}
