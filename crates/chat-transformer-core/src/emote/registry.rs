use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use skia_safe::codec::{
    bmp_decoder, gif_decoder, ico_decoder, jpeg_decoder, png_decoder, wbmp_decoder, Codec,
    FrameInfo, Options, SelectionPolicy,
};
use skia_safe::{Data, Image};

use crate::error::{Error, Result};

#[derive(Debug)]
pub struct EmoteEntry {
    pub frames: Vec<Image>,
    pub frame_durations_ms: Vec<u32>,
    pub width: i32,
    pub height: i32,
}

impl EmoteEntry {
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub fn frame_at(&self, time_ms: u64) -> &Image {
        if self.frames.len() <= 1 {
            return &self.frames[0];
        }
        let total_ms: u64 = self
            .frame_durations_ms
            .iter()
            .map(|duration| *duration as u64)
            .sum::<u64>()
            .max(1);
        let mut pos = time_ms % total_ms;
        for (index, duration) in self.frame_durations_ms.iter().enumerate() {
            let duration = *duration as u64;
            if pos < duration {
                return &self.frames[index];
            }
            pos -= duration;
        }
        self.frames.last().expect("animated emote has frames")
    }
}

#[derive(Debug, Default)]
pub struct EmoteRegistry {
    by_id: HashMap<String, Arc<EmoteEntry>>,
    by_name: HashMap<String, Arc<EmoteEntry>>,
}

impl EmoteRegistry {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn named_count(&self) -> usize {
        self.by_name.len()
    }

    pub fn get_twitch(&self, id: &str) -> Option<Arc<EmoteEntry>> {
        self.by_id.get(id).cloned()
    }

    pub fn get_named(&self, name: &str) -> Option<Arc<EmoteEntry>> {
        self.by_name.get(name).cloned()
    }

    pub fn insert_twitch(&mut self, id: impl Into<String>, bytes: &[u8]) -> Result<()> {
        let id = id.into();
        if self.by_id.contains_key(&id) {
            return Ok(());
        }
        let entry = Arc::new(decode_emote(bytes)?);
        self.by_id.insert(id, entry);
        Ok(())
    }

    pub fn insert_named(&mut self, name: impl Into<String>, bytes: &[u8]) -> Result<()> {
        let name = name.into();
        if self.by_name.contains_key(&name) {
            return Ok(());
        }
        let entry = Arc::new(decode_emote(bytes)?);
        self.by_name.insert(name, entry);
        Ok(())
    }

    pub fn scaled_width(&self, entry: &EmoteEntry, target_height: f64) -> f64 {
        if entry.height <= 0 {
            return target_height;
        }
        entry.width as f64 / entry.height as f64 * target_height
    }
}

fn skia_decoders() -> Vec<skia_safe::codec::codecs::Decoder> {
    vec![
        gif_decoder::decoder(),
        png_decoder::decoder(),
        bmp_decoder::decoder(),
        wbmp_decoder::decoder(),
        ico_decoder::decoder(),
        jpeg_decoder::decoder(),
    ]
}

pub fn decode_emote(bytes: &[u8]) -> Result<EmoteEntry> {
    let mut cursor = Cursor::new(bytes);
    let decoders = skia_decoders();
    if let Ok(mut codec) =
        Codec::from_stream(&mut cursor, &decoders, SelectionPolicy::PreferAnimation)
    {
        return decode_codec_frames(&mut codec);
    }

    decode_static_image(bytes)
}

fn decode_codec_frames(codec: &mut Codec<'_>) -> Result<EmoteEntry> {
    let frame_count = codec.get_frame_count().max(1);
    let width = codec.dimensions().width;
    let height = codec.dimensions().height;
    let mut frames = Vec::with_capacity(frame_count);
    let mut frame_durations_ms = Vec::with_capacity(frame_count);

    for frame_index in 0..frame_count {
        let mut options = Options::default();
        options.frame_index = frame_index;
        if frame_index > 0 {
            options.prior_frame = Some(frame_index - 1);
        }
        let frame_info = codec.get_frame_info(frame_index);
        frame_durations_ms.push(frame_duration_ms(frame_info.as_ref()));
        let image = codec
            .get_image(None, Some(&options))
            .map_err(|result| {
                Error::Other(format!("failed to decode emote frame {frame_index}: {result:?}"))
            })?;
        frames.push(image);
    }

    normalize_frame_durations(&mut frame_durations_ms);

    Ok(EmoteEntry {
        frames,
        frame_durations_ms,
        width,
        height,
    })
}

fn decode_static_image(bytes: &[u8]) -> Result<EmoteEntry> {
    let data = Data::new_copy(bytes);
    let image = Image::from_encoded(&data)
        .ok_or_else(|| Error::Other("failed to decode emote image".into()))?;
    Ok(EmoteEntry {
        width: image.width(),
        height: image.height(),
        frames: vec![image],
        frame_durations_ms: vec![100],
    })
}

fn frame_duration_ms(frame_info: Option<&FrameInfo>) -> u32 {
    match frame_info.map(|info| info.duration) {
        Some(duration) if duration > 0 => duration as u32,
        _ => 100,
    }
}

fn normalize_frame_durations(durations: &mut [u32]) {
    if durations.len() <= 1 {
        return;
    }
    let total: u32 = durations.iter().sum();
    if total == 0 || total == durations.len() as u32 {
        for duration in durations.iter_mut() {
            *duration = 100;
        }
        return;
    }
    for duration in durations.iter_mut() {
        if *duration == 0 {
            *duration = 100;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn emo_001_static_png_single_frame() {
        let entry = decode_emote(tiny_png()).unwrap();
        assert!(!entry.is_animated());
        assert_eq!(entry.frames.len(), 1);
    }

    #[test]
    fn emo_002_animated_gif_has_multiple_frames() {
        let bytes = include_bytes!("../../tests/fixtures/emote_animated.gif");
        let entry = decode_emote(bytes).unwrap();
        assert!(entry.is_animated());
        assert!(entry.frames.len() > 1);
        assert_eq!(entry.frame_durations_ms.len(), entry.frames.len());
    }

    #[test]
    fn emo_003_frame_index_advances_with_time() {
        let bytes = include_bytes!("../../tests/fixtures/emote_animated.gif");
        let entry = decode_emote(bytes).unwrap();
        assert!(entry.frames.len() > 1);
        let first = entry.frame_at(0) as *const Image;
        let after_first = entry.frame_at(entry.frame_durations_ms[0] as u64) as *const Image;
        assert_ne!(first, after_first);
    }
}
