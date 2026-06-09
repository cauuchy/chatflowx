use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chat_transformer_core::chat_log::{fetch_chat, ChatFetchOptions};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/chat")
            .join(name),
    )
    .unwrap()
}

#[tokio::test]
async fn chat_003_pagination_two_pages() {
    let server = MockServer::start().await;
    let page1 = fixture("gql_page1.json");
    let page2 = fixture("gql_page2.json");

    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page1))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page2))
        .mount(&server)
        .await;

    let output = std::env::temp_dir().join("chatflowx_chat_003.json");
    let root = fetch_chat(
        &reqwest::Client::new(),
        ChatFetchOptions {
            vod_id: 123_456,
            output_path: output.clone(),
            gql_base_url: format!("{}/gql", server.uri()),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();

    assert_eq!(root.comments.len(), 2);
    assert!(output.exists());
    let _ = std::fs::remove_file(output);
}

#[tokio::test]
async fn chat_004_retry_after_server_error() {
    let server = MockServer::start().await;
    let mut page1: serde_json::Value = serde_json::from_str(&fixture("gql_page1.json")).unwrap();
    page1["data"]["video"]["comments"]["pageInfo"]["hasNextPage"] = serde_json::json!(false);
    let page1 = page1.to_string();
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_clone = attempts.clone();

    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(move |_: &wiremock::Request| {
            let n = attempts_clone.fetch_add(1, Ordering::SeqCst);
            if n < 2 {
                ResponseTemplate::new(500)
            } else {
                ResponseTemplate::new(200).set_body_string(page1.clone())
            }
        })
        .mount(&server)
        .await;

    let output = std::env::temp_dir().join("chatflowx_chat_004.json");
    let root = fetch_chat(
        &reqwest::Client::new(),
        ChatFetchOptions {
            vod_id: 123_456,
            output_path: output.clone(),
            gql_base_url: format!("{}/gql", server.uri()),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();

    assert!(!root.comments.is_empty());
    assert!(attempts.load(Ordering::SeqCst) <= 10);
    let _ = std::fs::remove_file(output);
}

#[tokio::test]
async fn chat_005_trim_filters_output() {
    let server = MockServer::start().await;
    let page1 = fixture("gql_page1.json");
    let page2 = fixture("gql_page2.json");

    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page1))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page2))
        .mount(&server)
        .await;

    let output = std::env::temp_dir().join("chatflowx_chat_005.json");
    let root = fetch_chat(
        &reqwest::Client::new(),
        ChatFetchOptions {
            vod_id: 123_456,
            output_path: output.clone(),
            gql_base_url: format!("{}/gql", server.uri()),
            trim_start: Some(60.0),
            trim_end: Some(120.0),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();

    assert!(root
        .comments
        .iter()
        .all(|c| {
            let o = c.content_offset_seconds.unwrap_or(0.0);
            o >= 60.0 && o <= 120.0
        }));
    let _ = std::fs::remove_file(output);
}

#[tokio::test]
async fn chat_006_progress_monotonic() {
    let server = MockServer::start().await;
    let page1 = fixture("gql_page1.json");
    let page2 = fixture("gql_page2.json");

    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page1))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page2))
        .mount(&server)
        .await;

    let samples = Arc::new(Mutex::new(Vec::<f64>::new()));
    let samples_cb = samples.clone();
    let progress = Arc::new(move |pct: f64| {
        samples_cb.lock().unwrap().push(pct);
    });

    let output = std::env::temp_dir().join("chatflowx_chat_006.json");
    fetch_chat(
        &reqwest::Client::new(),
        ChatFetchOptions {
            vod_id: 123_456,
            output_path: output.clone(),
            gql_base_url: format!("{}/gql", server.uri()),
            vod_length_seconds: Some(120.0),
            ..Default::default()
        },
        Some(progress),
    )
    .await
    .unwrap();

    let values = samples.lock().unwrap().clone();
    assert!(!values.is_empty());
    for window in values.windows(2) {
        assert!(window[1] + f64::EPSILON >= window[0]);
    }
    assert!((values.last().copied().unwrap_or(0.0) - 100.0).abs() < f64::EPSILON);
    let _ = std::fs::remove_file(output);
}

#[tokio::test]
async fn chat_007_stops_pagination_after_trim_end() {
    let server = MockServer::start().await;
    let page1 = fixture("gql_page1.json");
    let mut page2: serde_json::Value = serde_json::from_str(&fixture("gql_page2.json")).unwrap();
    page2["data"]["video"]["comments"]["edges"][0]["node"]["contentOffsetSeconds"] =
        serde_json::json!(150.0);
    page2["data"]["video"]["comments"]["pageInfo"]["hasNextPage"] = serde_json::json!(true);
    let page2 = page2.to_string();

    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page1))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/gql"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page2))
        .mount(&server)
        .await;

    let output = std::env::temp_dir().join("chatflowx_chat_007.json");
    let root = fetch_chat(
        &reqwest::Client::new(),
        ChatFetchOptions {
            vod_id: 123_456,
            output_path: output.clone(),
            gql_base_url: format!("{}/gql", server.uri()),
            trim_start: Some(60.0),
            trim_end: Some(120.0),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();

    assert_eq!(root.comments.len(), 1);
    let _ = std::fs::remove_file(output);
}
