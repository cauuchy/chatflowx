use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use serde_json::Value;

use crate::chat_log::types::ChatRoot;
use crate::chat_log::upgrade::upgrade_chat_json;
use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy)]
pub struct DeserializeOptions {
    pub get_comments: bool,
    pub only_first_and_last_comments: bool,
    pub get_embeds: bool,
    pub trim_start: Option<f64>,
    pub trim_end: Option<f64>,
}

impl Default for DeserializeOptions {
    fn default() -> Self {
        Self {
            get_comments: true,
            only_first_and_last_comments: false,
            get_embeds: true,
            trim_start: None,
            trim_end: None,
        }
    }
}

pub fn deserialize(path: impl AsRef<Path>, options: DeserializeOptions) -> Result<ChatRoot> {
    let path = path.as_ref();
    if !path.exists() {
        return Err(Error::FileNotFound {
            path: path.to_path_buf(),
        });
    }

    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut data = Vec::new();
    reader.read_to_end(&mut data)?;
    let value = decode_chat_bytes(&data, path)?;
    let mut root: ChatRoot = parse_root_value(value, &options)?;

    if options.get_comments && options.only_first_and_last_comments && !root.comments.is_empty() {
        let first = root.comments.first().cloned();
        let last = root.comments.last().cloned();
        root.comments = match (first, last) {
            (Some(a), Some(b)) if a.id != b.id => vec![a, b],
            (Some(a), _) => vec![a],
            _ => Vec::new(),
        };
    }

    upgrade_chat_json(&mut root);

    if let Some(trim_start) = options.trim_start {
        root.comments.retain(|c| c.content_offset_seconds.unwrap_or(0.0) >= trim_start);
        if let Some(video) = &mut root.video {
            video.start = Some(trim_start);
        }
    }
    if let Some(trim_end) = options.trim_end {
        root.comments.retain(|c| c.content_offset_seconds.unwrap_or(0.0) <= trim_end);
        if let Some(video) = &mut root.video {
            video.end = Some(trim_end);
        }
    }

    Ok(root)
}

fn parse_root_value(value: Value, options: &DeserializeOptions) -> Result<ChatRoot> {
    let mut root: ChatRoot = if !options.get_comments {
        let mut map = match value {
            Value::Object(m) => m,
            _ => return Err(Error::Other("root must be a JSON object".into())),
        };
        map.remove("comments");
        serde_json::from_value(Value::Object(map))?
    } else {
        serde_json::from_value(value)?
    };

    if !options.get_embeds {
        root.embedded_data = None;
    }

    Ok(root)
}

fn decode_chat_bytes(data: &[u8], path: &Path) -> Result<Value> {
    if data.len() < 4 {
        return Err(Error::InvalidChatFormat {
            path: path.to_path_buf(),
        });
    }

    if data[0] == 0x1F && data[1] == 0x8B {
        let mut gz = GzDecoder::new(data);
        let mut body = String::new();
        gz.read_to_string(&mut body)?;
        return parse_json_str(&body);
    }

    if data.starts_with(&[0xEF, 0xBB, 0xBF]) || data[0] == b'{' {
        let text = String::from_utf8_lossy(data).into_owned();
        return parse_json_str(&text);
    }

    Err(Error::InvalidChatFormat {
        path: path.to_path_buf(),
    })
}

fn parse_json_str(text: &str) -> Result<Value> {
    // serde_json does not support comments/trailing commas natively;
    // strip // comments for test fixtures compatibility.
    let cleaned = strip_json_comments(text);
    Ok(serde_json::from_str(&cleaned)?)
}

fn strip_json_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    let mut escape = false;

    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
            }
            '/' if matches!(chars.peek(), Some('/')) => {
                chars.next();
                while let Some(c) = chars.next() {
                    if c == '\n' {
                        out.push(c);
                        break;
                    }
                }
            }
            _ => out.push(ch),
        }
    }

    out
}
