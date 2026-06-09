use chat_transformer_core::config::AppSettings;
use chatflowx_lib::commands::{ProgressEvent, StartJobRequest};
use chatflowx_lib::job_runner::phase_to_string;
use chatflowx_lib::state::AppState;
use chat_transformer_core::job::JobPhase;
use std::time::Instant;

#[test]
fn ipc_007_settings_roundtrip() {
    let state = AppState::new();
    let settings = AppSettings {
        oauth_token: Some("test-token".into()),
        download_threads: 8,
        ..Default::default()
    };
    state.save_settings(settings.clone()).unwrap();
    assert_eq!(state.get_settings(), settings);
}

#[test]
fn ipc_001_progress_event_serializes() {
    let event = ProgressEvent {
        job_id: "job-1".into(),
        phase: phase_to_string(JobPhase::FetchParallel),
        overall_percent: 45.0,
        video_percent: 50.0,
        chat_percent: 100.0,
        render_percent: 0.0,
        composite_percent: 0.0,
        status_message: "test".into(),
    };
    let json = serde_json::to_string(&event).unwrap();
    assert!(json.contains("fetch_parallel"));
    assert!(json.contains("overall_percent"));
}

#[test]
fn ipc_009_validate_trim_rejects_invalid_range() {
    let err = chatflowx_lib::commands::validate_trim_cmd(
        chatflowx_lib::commands::ValidateTrimRequest {
            trim_beginning: Some(180.0),
            trim_ending: Some(60.0),
            vod_length_seconds: Some(3600.0),
        },
    )
    .expect_err("should fail");
    assert!(err.contains("before"));
}

#[test]
fn ipc_009_validate_trim_accepts_e2e_range() {
    chatflowx_lib::commands::validate_trim_cmd(
        chatflowx_lib::commands::ValidateTrimRequest {
            trim_beginning: Some(60.0),
            trim_ending: Some(180.0),
            vod_length_seconds: Some(3600.0),
        },
    )
    .expect("60-180 trim");
}

#[test]
fn ipc_002_start_job_request_fields() {
    let req = StartJobRequest {
        vod_input: "123".into(),
        output_path: "out.mp4".into(),
        vod_length_seconds: Some(3600.0),
        trim_beginning: Some(60.0),
        trim_ending: Some(120.0),
    };
    assert_eq!(req.trim_beginning, Some(60.0));
}

#[test]
fn ipc_008_open_output_folder() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("out.mp4");
    std::fs::write(&file, b"test").unwrap();
    chatflowx_lib::commands::open_output_folder(file.to_string_lossy().into_owned())
        .expect("open folder");
}

#[test]
fn ipc_013_open_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("out.mp4");
    std::fs::write(&file, b"test").unwrap();
    chatflowx_lib::commands::open_output_file(file.to_string_lossy().into_owned())
        .expect("open file");
}

#[test]
fn ipc_001_preview_parse_fast() {
    let start = Instant::now();
    let id = chat_transformer_core::url::parse_vod_id("1234567890").unwrap();
    assert_eq!(id, 1_234_567_890);
    assert!(start.elapsed().as_millis() < 500);
}
