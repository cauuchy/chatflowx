mod registry;
mod split;

pub use registry::{collect_emoji_keys, load_emoji_registry, EmojiRegistry};
pub use split::{emoji_cache_key, grapheme_is_emoji, split_text_to_parts};
