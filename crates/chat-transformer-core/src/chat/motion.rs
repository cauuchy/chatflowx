use crate::chat::plan::{ChatComment, LayoutPlan};

pub fn position_at(comment: &ChatComment, t: f64, video_width: u32) -> f64 {
    video_width as f64 - (t - comment.offset_seconds) * comment.speed_px_per_sec
}

pub fn active_comments<'a>(plan: &'a LayoutPlan, t: f64) -> Vec<&'a ChatComment> {
    plan.comments
        .iter()
        .filter(|c| t >= c.offset_seconds && t < c.expire_seconds)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::plan::ChatComment;

    fn sample_comment() -> ChatComment {
        ChatComment {
            id: "1".into(),
            text: "test".into(),
            parts: vec![crate::chat::plan::CommentPart::Text {
                text: "test".into(),
            }],
            color: "#FFF".into(),
            offset_seconds: 10.0,
            expire_seconds: 20.0,
            lane_index: 0,
            lane_y: 36.0,
            width_px: 100.0,
            height_px: 36.0,
            speed_px_per_sec: 180.0,
        }
    }

    #[test]
    fn dmk_001_position_at_offset() {
        let c = sample_comment();
        assert_eq!(position_at(&c, 10.0, 1920), 1920.0);
    }

    #[test]
    fn dmk_002_position_after_one_second() {
        let c = sample_comment();
        assert_eq!(position_at(&c, 11.0, 1920), 1920.0 - 180.0);
    }

    #[test]
    fn dmk_003_inactive_outside_window() {
        let plan = LayoutPlan {
            video_width: 1920,
            video_height: 1080,
            comments: vec![sample_comment()],
        };
        assert!(active_comments(&plan, 5.0).is_empty());
        assert!(active_comments(&plan, 25.0).is_empty());
        assert_eq!(active_comments(&plan, 15.0).len(), 1);
    }
}
