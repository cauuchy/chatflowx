use std::fs;

use chat_transformer_core::chat_log::{Comment, Message};
use chat_transformer_core::chat::{plan, LayoutOptions, LayoutPlan};

fn fixture_comments() -> Vec<Comment> {
    vec![
        Comment {
            id: Some("g1".into()),
            content_offset_seconds: Some(0.0),
            message: Some(Message {
                body: Some("Alpha".into()),
                user_color: Some("#FFFFFF".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        Comment {
            id: Some("g2".into()),
            content_offset_seconds: Some(1.0),
            message: Some(Message {
                body: Some("Beta".into()),
                user_color: Some("#FF0000".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    ]
}

fn golden_options() -> LayoutOptions {
    LayoutOptions {
        lane_count: 2,
        ..Default::default()
    }
}

#[test]
fn lay_010_matches_golden_snapshot() {
    let golden_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/chat_flow/layout_golden.json");

    let actual = plan(&fixture_comments(), &golden_options(), None);

    let expected: LayoutPlan =
        serde_json::from_str(&fs::read_to_string(&golden_path).unwrap()).unwrap();
    assert_eq!(actual, expected);
}
