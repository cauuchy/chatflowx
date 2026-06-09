use std::sync::OnceLock;

use regex::Regex;
use unicode_segmentation::UnicodeSegmentation;

use crate::chat::CommentPart;

fn emoji_char_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\p{Extended_Pictographic}")
            .expect("emoji detection regex")
    })
}

pub fn emoji_cache_key(grapheme: &str) -> String {
    grapheme
        .chars()
        .filter(|ch| (*ch as u32) != 0xFE0F)
        .map(|ch| format!("{:X}", ch as u32))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn grapheme_is_emoji(grapheme: &str) -> bool {
    if grapheme.is_empty() {
        return false;
    }
    if grapheme.len() == 1 {
        if let Some(ch) = grapheme.chars().next() {
            if ch.is_ascii() {
                return false;
            }
        }
    }
    emoji_char_re().is_match(grapheme)
}

pub fn split_text_to_parts(text: &str) -> Vec<CommentPart> {
    let mut parts = Vec::new();
    let mut current_text = String::new();

    for grapheme in text.graphemes(true) {
        if grapheme_is_emoji(grapheme) {
            if !current_text.is_empty() {
                parts.push(CommentPart::Text {
                    text: std::mem::take(&mut current_text),
                });
            }
            parts.push(CommentPart::Emoji {
                key: emoji_cache_key(grapheme),
            });
        } else {
            current_text.push_str(grapheme);
        }
    }

    if !current_text.is_empty() {
        parts.push(CommentPart::Text { text: current_text });
    }

    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emj_001_splits_grinning_face() {
        let parts = split_text_to_parts("hello 😀 world");
        assert_eq!(parts.len(), 3);
        assert!(matches!(&parts[0], CommentPart::Text { text } if text == "hello "));
        assert!(matches!(&parts[1], CommentPart::Emoji { key } if key == "1F600"));
        assert!(matches!(&parts[2], CommentPart::Text { text } if text == " world"));
    }

    #[test]
    fn emj_002_ascii_only() {
        let parts = split_text_to_parts("hello");
        assert_eq!(parts.len(), 1);
        assert!(matches!(&parts[0], CommentPart::Text { text } if text == "hello"));
    }

    #[test]
    fn emj_003_cache_key_skips_variation_selector() {
        assert_eq!(emoji_cache_key("❤️"), "2764");
    }
}
