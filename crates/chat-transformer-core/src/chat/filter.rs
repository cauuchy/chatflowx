use crate::chat_log::Comment;

/// カンマ区切りの NG ワード文字列をパースする（前後空白は無視、大文字小文字は区別しない）。
pub fn parse_ng_words(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect()
}

pub fn comment_message_text(comment: &Comment) -> String {
    let Some(message) = comment.message.as_ref() else {
        return String::new();
    };
    if let Some(body) = message.body.as_ref() {
        if !body.is_empty() {
            return body.clone();
        }
    }
    message
        .fragments
        .iter()
        .filter_map(|fragment| fragment.text.clone())
        .collect::<Vec<_>>()
        .join("")
}

/// コメント本文に NG ワードが含まれる場合 true。
pub fn comment_blocked_by_ng_words(comment: &Comment, ng_words: &[String]) -> bool {
    if ng_words.is_empty() {
        return false;
    }
    let text = comment_message_text(comment);
    if text.is_empty() {
        return false;
    }
    let haystack = text.to_lowercase();
    ng_words.iter().any(|needle| haystack.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_log::{Comment, Message};

    #[test]
    fn flt_001_parse_ng_words_splits_on_comma() {
        assert_eq!(
            parse_ng_words(" spam , bad ,,  "),
            vec![String::from("spam"), String::from("bad")]
        );
    }

    #[test]
    fn flt_002_comment_blocked_case_insensitive_contains() {
        let comment = Comment {
            message: Some(Message {
                body: Some("Hello SPAM world".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(comment_blocked_by_ng_words(
            &comment,
            &parse_ng_words("spam")
        ));
        assert!(!comment_blocked_by_ng_words(
            &comment,
            &parse_ng_words("eggs")
        ));
    }

    #[test]
    fn flt_003_comment_blocked_uses_fragment_text_without_body() {
        let comment = Comment {
            message: Some(Message {
                body: None,
                fragments: vec![crate::chat_log::Fragment {
                    text: Some("NGWORD here".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(comment_blocked_by_ng_words(
            &comment,
            &parse_ng_words("ngword")
        ));
    }
}
