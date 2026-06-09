use crate::chat::CommentPart;
use crate::chat_log::{Comment, Fragment};
use crate::emoji::split_text_to_parts;
use crate::emote::registry::EmoteRegistry;

pub fn comment_has_visible_content(comment: &Comment) -> bool {
    comment.message.as_ref().is_some_and(|message| {
        if message
            .fragments
            .iter()
            .any(|fragment| fragment_emoticon_id(fragment).is_some())
        {
            return true;
        }
        message
            .body
            .as_ref()
            .is_some_and(|body| !body.trim().is_empty())
    })
}

pub fn build_comment_parts(comment: &Comment, registry: &EmoteRegistry) -> Vec<CommentPart> {
    let Some(message) = comment.message.as_ref() else {
        return Vec::new();
    };

    let mut raw_parts = Vec::new();
    if !message.fragments.is_empty() {
        for fragment in &message.fragments {
            if let Some(id) = fragment_emoticon_id(fragment) {
                raw_parts.push(CommentPart::TwitchEmote { id });
            } else if let Some(text) = &fragment.text {
                if !text.is_empty() {
                    raw_parts.push(CommentPart::Text {
                        text: text.clone(),
                    });
                }
            }
        }
    } else if let Some(body) = &message.body {
        if !body.is_empty() {
            raw_parts.push(CommentPart::Text {
                text: body.clone(),
            });
        }
    }

    let with_emotes = expand_named_emotes_in_parts(raw_parts, registry);
    split_emojis_in_parts(with_emotes)
}

fn split_emojis_in_parts(parts: Vec<CommentPart>) -> Vec<CommentPart> {
    let mut out = Vec::new();
    for part in parts {
        match part {
            CommentPart::Text { text } => out.extend(split_text_to_parts(&text)),
            other => out.push(other),
        }
    }
    out
}

fn fragment_emoticon_id(fragment: &Fragment) -> Option<String> {
    fragment.emoticon.as_ref().and_then(|value| {
        value
            .get("emoticon_id")
            .or_else(|| value.get("emoticonID"))
            .and_then(|id| id.as_str())
            .map(str::to_string)
    })
}

fn expand_named_emotes_in_parts(
    parts: Vec<CommentPart>,
    registry: &EmoteRegistry,
) -> Vec<CommentPart> {
    if registry.named_count() == 0 {
        return parts;
    }

    let mut out = Vec::new();
    for part in parts {
        match part {
            CommentPart::Text { text } => out.extend(tokenize_third_party(&text, registry)),
            other => out.push(other),
        }
    }
    out
}

fn tokenize_third_party(text: &str, registry: &EmoteRegistry) -> Vec<CommentPart> {
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut current_text = String::new();
    let mut needs_space_before_next_text = false;

    for word in words {
        if registry.get_named(word).is_some() {
            if !current_text.is_empty() {
                out.push(CommentPart::Text {
                    text: std::mem::take(&mut current_text),
                });
            }
            out.push(CommentPart::NamedEmote {
                name: word.to_string(),
            });
            needs_space_before_next_text = true;
        } else {
            if needs_space_before_next_text {
                current_text.push(' ');
                needs_space_before_next_text = false;
            } else if !current_text.is_empty() {
                current_text.push(' ');
            }
            current_text.push_str(word);
        }
    }

    if !current_text.is_empty() {
        out.push(CommentPart::Text { text: current_text });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_log::Message;

    #[test]
    fn builds_twitch_emote_part_from_fragment() {
        let comment = Comment {
            message: Some(Message {
                body: Some("Kappa".into()),
                fragments: vec![Fragment {
                    text: Some("Kappa".into()),
                    emoticon: Some(serde_json::json!({ "emoticon_id": "25" })),
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let parts = build_comment_parts(&comment, &EmoteRegistry::empty());
        assert_eq!(parts.len(), 1);
        assert!(matches!(parts[0], CommentPart::TwitchEmote { .. }));
    }

    fn tiny_png() -> &'static [u8] {
        &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ]
    }

    #[test]
    fn splits_emoji_in_comment_text() {
        let comment = Comment {
            message: Some(Message {
                body: Some("GG 😀".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let parts = build_comment_parts(&comment, &EmoteRegistry::empty());
        assert_eq!(parts.len(), 2);
        assert!(matches!(&parts[0], CommentPart::Text { text } if text == "GG "));
        assert!(matches!(&parts[1], CommentPart::Emoji { key } if key == "1F600"));
    }

    #[test]
    fn tokenizes_named_emote_in_text() {
        let mut registry = EmoteRegistry::empty();
        registry.insert_named("Kappa", tiny_png()).unwrap();

        let parts = tokenize_third_party("hello Kappa world", &registry);
        assert_eq!(parts.len(), 3);
        assert!(matches!(&parts[0], CommentPart::Text { text } if text == "hello"));
        assert!(matches!(&parts[1], CommentPart::NamedEmote { name } if name == "Kappa"));
        assert!(matches!(&parts[2], CommentPart::Text { text } if text == " world"));
    }
}
