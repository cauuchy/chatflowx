use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

use crate::process::command;
use std::sync::Arc;

use skia_safe::{
    surfaces, AlphaType, Canvas, Color, ColorType, Font, FontMetrics, FontMgr, FontStyle,
    ImageInfo, Paint, PaintStyle,
};

use crate::chat::motion::position_at;
use crate::chat::plan::{ChatComment, CommentPart, LayoutPlan, LayoutOptions};
use crate::config::{detect_ffmpeg, DEFAULT_FONT_FAMILY};
use crate::emoji::EmojiRegistry;
use crate::emote::EmoteRegistry;
use crate::error::{Error, Result};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub font_size_px: f32,
    pub outline_width: f32,
    pub font_family: String,
    /// テキスト・エモート・絵文字の描画透明度（0.0〜1.0）。
    pub content_opacity: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderTimeline {
    pub duration_seconds: f64,
    pub time_offset_seconds: f64,
}

impl Default for RenderTimeline {
    fn default() -> Self {
        Self {
            duration_seconds: 1.0,
            time_offset_seconds: 0.0,
        }
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60,
            font_size_px: 50.0,
            outline_width: 3.5,
            font_family: DEFAULT_FONT_FAMILY.into(),
            content_opacity: 1.0,
        }
    }
}

impl From<&LayoutOptions> for RenderOptions {
    fn from(opts: &LayoutOptions) -> Self {
        Self {
            width: opts.video_width,
            height: opts.video_height,
            font_size_px: opts.font_size_px as f32,
            ..Default::default()
        }
    }
}

pub type RenderProgressFn = Arc<dyn Fn(f64) + Send + Sync>;

/// 長時間 VOD でフレーム数が爆発しないよう上限（60fps × 1時間相当）。
const MAX_RENDER_FRAMES: u32 = 216_000;
/// 1フレームあたりの最大移動量（px）。これを超えるとカクつきやすいので FPS を上げる。
const MAX_SCROLL_PIXELS_PER_FRAME: f64 = 1.0;
/// 弾幕レンダリング・合成で使う FPS の上限。
pub const MAX_SMOOTH_RENDER_FPS: u32 = 240;

pub fn render_timeline(
    trim_beginning: Option<f64>,
    trim_ending: Option<f64>,
    vod_length_seconds: Option<f64>,
    plan: &LayoutPlan,
) -> RenderTimeline {
    let time_offset = trim_beginning.unwrap_or(0.0);
    let duration = match trim_ending {
        Some(end) => (end - time_offset).max(1.0),
        None => vod_length_seconds
            .map(|len| (len - time_offset).max(1.0))
            .unwrap_or_else(|| {
                plan.comments
                    .iter()
                    .map(|c| c.expire_seconds)
                    .fold(1.0_f64, f64::max)
                    - time_offset
            })
            .max(1.0),
    };
    RenderTimeline {
        duration_seconds: duration,
        time_offset_seconds: time_offset,
    }
}

pub fn normalize_plan_for_render(plan: LayoutPlan, timeline: &RenderTimeline) -> LayoutPlan {
    let duration = timeline.duration_seconds;
    let offset = timeline.time_offset_seconds;
    let comments = plan
        .comments
        .into_iter()
        .filter_map(|mut comment| {
            let start = comment.offset_seconds - offset;
            let end = comment.expire_seconds - offset;
            if end <= 0.0 || start >= duration {
                return None;
            }
            comment.offset_seconds = start.max(0.0);
            comment.expire_seconds = end.min(duration).max(comment.offset_seconds);
            Some(comment)
        })
        .collect();
    LayoutPlan {
        comments,
        ..plan
    }
}

pub fn measure_text_width(text: &str, options: &RenderOptions) -> Result<f32> {
    let font = load_font(options)?;
    let (width, _) = font.measure_str(text, Some(&Paint::default()));
    Ok(width)
}

pub fn sample_pixel_alpha(
    plan: &LayoutPlan,
    options: &RenderOptions,
    frame_index: u32,
    emotes: Option<&EmoteRegistry>,
    emojis: Option<&EmojiRegistry>,
) -> Result<u8> {
    let prepared = PreparedRenderPlan::prepare(plan.clone(), emotes, emojis);
    let frame = render_frame_to_rgba(&prepared, options, frame_index)?;
    Ok(frame[3])
}

/// テスト用: 小さいプランを CHAT_RGBA1 ファイルへ書き出す。
pub fn render_overlay(
    plan: &LayoutPlan,
    options: &RenderOptions,
    output_path: impl AsRef<Path>,
    emotes: Option<&EmoteRegistry>,
    emojis: Option<&EmojiRegistry>,
) -> Result<()> {
    let duration = plan
        .comments
        .iter()
        .map(|c| c.expire_seconds)
        .fold(1.0_f64, f64::max);
    let timeline = RenderTimeline {
        duration_seconds: duration,
        time_offset_seconds: 0.0,
    };
    render_overlay_rgba(plan, options, &timeline, output_path, None, emotes, emojis)
}

pub fn max_scroll_speed_in_plan(plan: &LayoutPlan) -> f64 {
    plan.comments
        .iter()
        .map(|comment| comment.speed_px_per_sec)
        .fold(0.0_f64, f64::max)
}

pub fn effective_render_fps(
    requested_fps: u32,
    video_fps: Option<f64>,
    max_scroll_speed_px_sec: f64,
) -> u32 {
    let base_fps = video_fps
        .filter(|fps| fps.is_finite() && *fps > 0.0)
        .map(|fps| fps.round().max(1.0) as u32)
        .unwrap_or_else(|| requested_fps.max(1));
    let speed_fps = if max_scroll_speed_px_sec > 0.0 {
        (max_scroll_speed_px_sec / MAX_SCROLL_PIXELS_PER_FRAME).ceil() as u32
    } else {
        1
    };
    let target = base_fps.max(speed_fps).min(MAX_SMOOTH_RENDER_FPS);
    snap_fps_to_video_multiple(target, base_fps)
}

/// 合成時のフレーム落ちを減らすため、本編 FPS の整数倍に揃える。
fn snap_fps_to_video_multiple(target_fps: u32, video_fps: u32) -> u32 {
    let video_fps = video_fps.max(1);
    let multiplier = (target_fps as f64 / video_fps as f64).ceil().max(1.0) as u32;
    (video_fps * multiplier).min(MAX_SMOOTH_RENDER_FPS).max(video_fps)
}

fn abort_render_if_cancelled(cancel: Option<&CancellationToken>, child: &mut Child) -> Result<()> {
    if cancel.is_some_and(|token| token.is_cancelled()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Job {
            message: "cancelled".into(),
        });
    }
    Ok(())
}

pub fn render_overlay_video(
    plan: &LayoutPlan,
    options: &RenderOptions,
    timeline: &RenderTimeline,
    output_path: impl AsRef<Path>,
    ffmpeg_path: Option<&Path>,
    video_fps: Option<f64>,
    on_progress: Option<RenderProgressFn>,
    emotes: Option<&EmoteRegistry>,
    emojis: Option<&EmojiRegistry>,
    cancel: Option<&CancellationToken>,
) -> Result<()> {
    let output_path = output_path.as_ref();
    let ffmpeg = ffmpeg_path
        .map(PathBuf::from)
        .or_else(detect_ffmpeg)
        .ok_or_else(|| Error::Ffmpeg {
            message: "ffmpeg not found (vendor/ffmpeg または設定を確認)".into(),
        })?;

    let normalized = normalize_plan_for_render(plan.clone(), timeline);
    let max_speed = max_scroll_speed_in_plan(&normalized);
    let prepared = PreparedRenderPlan::prepare(normalized, emotes, emojis);
    let target_fps = effective_render_fps(options.fps, video_fps, max_speed);
    let (fps, frame_count) = render_fps_and_frame_count(timeline.duration_seconds, target_fps);
    let mut render_options = options.clone();
    render_options.fps = fps;

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut encode_args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        frame_pix_fmt().into(),
        "-s".into(),
        format!("{}x{}", options.width, options.height),
        "-r".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ];
    encode_args.extend(overlay_video_encoder_args(output_path));
    encode_args.push(
        output_path
            .to_str()
            .unwrap_or("chat.mp4")
            .to_string(),
    );

    let mut child = command(&ffmpeg).args(&encode_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    let mut stdin = child.stdin.take().ok_or_else(|| Error::Ffmpeg {
        message: "failed to open ffmpeg stdin".into(),
    })?;

    for frame in 0..frame_count {
        abort_render_if_cancelled(cancel, &mut child)?;
        let rgba = render_frame_to_rgba(&prepared, &render_options, frame)?;
        stdin.write_all(&rgba).map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;
        if let Some(ref progress) = on_progress {
            progress(((frame + 1) as f64 / frame_count as f64) * 100.0);
        }
    }
    drop(stdin);

    let output = child.wait_with_output().map_err(|e| Error::Ffmpeg {
        message: e.to_string(),
    })?;
    if !output.status.success() {
        return Err(Error::Ffmpeg {
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(())
}

fn render_overlay_rgba(
    plan: &LayoutPlan,
    options: &RenderOptions,
    timeline: &RenderTimeline,
    output_path: impl AsRef<Path>,
    on_progress: Option<RenderProgressFn>,
    emotes: Option<&EmoteRegistry>,
    emojis: Option<&EmojiRegistry>,
) -> Result<()> {
    let output_path = output_path.as_ref();
    let normalized = normalize_plan_for_render(plan.clone(), timeline);
    let max_speed = max_scroll_speed_in_plan(&normalized);
    let prepared = PreparedRenderPlan::prepare(normalized, emotes, emojis);
    let target_fps = effective_render_fps(options.fps, None, max_speed);
    let (fps, frame_count) =
        render_fps_and_frame_count(timeline.duration_seconds, target_fps);
    let mut render_options = options.clone();
    render_options.fps = fps;

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut file = File::create(output_path)?;
    write_rgba_header(
        &mut file,
        options.width,
        options.height,
        fps,
        frame_count,
    )?;

    for frame in 0..frame_count {
        let rgba = render_frame_to_rgba(&prepared, &render_options, frame)?;
        file.write_all(&rgba)?;
        if let Some(ref progress) = on_progress {
            progress(((frame + 1) as f64 / frame_count as f64) * 100.0);
        }
    }

    Ok(())
}

fn frame_count(duration_seconds: f64, fps: u32) -> u32 {
    ((duration_seconds * fps as f64).ceil() as u32).max(1)
}

fn render_fps_and_frame_count(duration_seconds: f64, requested_fps: u32) -> (u32, u32) {
    let requested_fps = requested_fps.max(1);
    let frames = frame_count(duration_seconds, requested_fps);
    if frames <= MAX_RENDER_FRAMES {
        return (requested_fps, frames);
    }
    let capped_fps = ((MAX_RENDER_FRAMES as f64) / duration_seconds)
        .floor()
        .max(1.0) as u32;
    (capped_fps, frame_count(duration_seconds, capped_fps))
}

struct PreparedRenderPlan<'a> {
    sorted_comments: Vec<ChatComment>,
    lookup_window: f64,
    emotes: Option<&'a EmoteRegistry>,
    emojis: Option<&'a EmojiRegistry>,
}

impl<'a> PreparedRenderPlan<'a> {
    fn prepare(
        layout: LayoutPlan,
        emotes: Option<&'a EmoteRegistry>,
        emojis: Option<&'a EmojiRegistry>,
    ) -> Self {
        let lookup_window = layout
            .comments
            .iter()
            .map(|c| (c.expire_seconds - c.offset_seconds).max(1.0))
            .fold(30.0_f64, f64::max);
        let mut sorted_comments = layout.comments;
        sorted_comments.sort_by(|a, b| {
            a.offset_seconds
                .partial_cmp(&b.offset_seconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Self {
            sorted_comments,
            lookup_window,
            emotes,
            emojis,
        }
    }

    fn active_at(&self, t: f64) -> Vec<&ChatComment> {
        let min_offset = (t - self.lookup_window).max(0.0);
        let start = self
            .sorted_comments
            .partition_point(|c| c.offset_seconds < min_offset);
        let end = self
            .sorted_comments
            .partition_point(|c| c.offset_seconds <= t);
        self.sorted_comments[start..end]
            .iter()
            .filter(|c| t < c.expire_seconds)
            .collect()
    }
}

fn overlay_video_encoder_args(output_path: &Path) -> Vec<String> {
    match output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
    {
        "webm" => vec![
            "-c:v".into(),
            "libvpx-vp9".into(),
            "-pix_fmt".into(),
            "yuva420p".into(),
        ],
        _ => vec![
            "-c:v".into(),
            "qtrle".into(),
            "-pix_fmt".into(),
            "argb".into(),
            "-f".into(),
            "mov".into(),
        ],
    }
}

fn load_font(options: &RenderOptions) -> Result<Font> {
    let mgr = FontMgr::new();
    let families = [
        options.font_family.as_str(),
        DEFAULT_FONT_FAMILY,
        "ＭＳ ゴシック",
        "Yu Gothic UI",
        "Meiryo",
        "Noto Sans CJK JP",
        "Segoe UI",
    ];

    let typeface = families
        .iter()
        .filter_map(|family| mgr.match_family_style(family, FontStyle::normal()))
        .next()
        .or_else(|| mgr.legacy_make_typeface(None, FontStyle::normal()))
        .ok_or_else(|| Error::Other("no system font available".into()))?;

    let mut font = Font::from_typeface(typeface, options.font_size_px);
    font.set_subpixel(true);
    Ok(font)
}

fn write_rgba_header(
    file: &mut File,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u32,
) -> std::io::Result<()> {
    writeln!(file, "CHAT_RGBA1")?;
    writeln!(file, "{width}")?;
    writeln!(file, "{height}")?;
    writeln!(file, "{fps}")?;
    writeln!(file, "{frame_count}")?;
    Ok(())
}

/// Skia のフレームバッファを FFmpeg rawvideo に渡す際のピクセル形式（straight alpha）。
/// Skia は Premul で描画するため、出力前に `unpremultiply_rgba_inplace` で変換する。
pub fn frame_pix_fmt() -> &'static str {
    "rgba"
}

/// Premul RGBA → straight RGBA（FFmpeg overlay 用）。
pub fn unpremultiply_rgba_inplace(bytes: &mut [u8]) {
    for chunk in bytes.chunks_exact_mut(4) {
        let a = chunk[3];
        if a == 0 {
            chunk[0] = 0;
            chunk[1] = 0;
            chunk[2] = 0;
            continue;
        }
        if a < 255 {
            let scale = 255.0 / f32::from(a);
            chunk[0] = (f32::from(chunk[0]) * scale).round().clamp(0.0, 255.0) as u8;
            chunk[1] = (f32::from(chunk[1]) * scale).round().clamp(0.0, 255.0) as u8;
            chunk[2] = (f32::from(chunk[2]) * scale).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn create_render_surface(width: i32, height: i32) -> Result<skia_safe::Surface> {
    let info = ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );
    surfaces::raster(&info, None, None)
        .ok_or_else(|| Error::Other("failed to create skia surface".into()))
}

fn render_frame_to_rgba(
    plan: &PreparedRenderPlan<'_>,
    options: &RenderOptions,
    frame: u32,
) -> Result<Vec<u8>> {
    let t = (frame as f64 + 0.5) / options.fps as f64;
    let mut surface = create_render_surface(options.width as i32, options.height as i32)?;
    let canvas = surface.canvas();
    canvas.clear(Color::TRANSPARENT);

    let font = load_font(options)?;
    let time_ms = (t * 1000.0).round() as u64;
    for comment in plan.active_at(t) {
        let x = position_at(comment, t, options.width) as f32;
        draw_comment(
            canvas,
            comment,
            x,
            options,
            &font,
            plan.emotes,
            plan.emojis,
            time_ms,
        );
    }

    let pixmap = surface
        .peek_pixels()
        .ok_or_else(|| Error::Other("failed to peek pixels".into()))?;
    let mut bytes = pixmap
        .bytes()
        .ok_or_else(|| Error::Other("failed to read pixel bytes".into()))?
        .to_vec();
    unpremultiply_rgba_inplace(&mut bytes);
    Ok(bytes)
}

fn draw_comment(
    canvas: &Canvas,
    comment: &ChatComment,
    x: f32,
    options: &RenderOptions,
    font: &Font,
    emotes: Option<&EmoteRegistry>,
    emojis: Option<&EmojiRegistry>,
    time_ms: u64,
) {
    let y = comment.lane_y as f32;
    let (_, font_metrics) = font.metrics();
    let opacity = options.content_opacity.clamp(0.0, 1.0);
    let base_fill = parse_hex_color(&comment.color);
    let fill_color = color_with_opacity(base_fill, opacity);
    let emote_height = options.font_size_px;

    let mut outline_paint = Paint::default();
    outline_paint.set_color(color_with_opacity(
        outline_color_for_fill(base_fill),
        opacity,
    ));
    outline_paint.set_style(PaintStyle::Stroke);
    outline_paint.set_stroke_width(text_outline_width(options));
    outline_paint.set_anti_alias(true);

    let mut fill_paint = Paint::default();
    fill_paint.set_color(fill_color);
    fill_paint.set_anti_alias(true);

    let parts = if comment.parts.is_empty() {
        vec![CommentPart::Text {
            text: comment.text.clone(),
        }]
    } else {
        comment.parts.clone()
    };

    let mut cursor_x = x;
    for part in parts {
        match part {
            CommentPart::Text { text } => {
                if text.is_empty() {
                    continue;
                }
                let origin = (cursor_x, y);
                canvas.draw_str(&text, origin, font, &outline_paint);
                canvas.draw_str(&text, origin, font, &fill_paint);
                let (width, _) = font.measure_str(&text, Some(&fill_paint));
                cursor_x += width;
            }
            CommentPart::TwitchEmote { id } => {
                if let Some(registry) = emotes {
                    if let Some(entry) = registry.get_twitch(&id) {
                        cursor_x += draw_emote(
                            canvas,
                            &entry,
                            cursor_x,
                            y,
                            emote_height,
                            time_ms,
                            &font_metrics,
                            opacity,
                        );
                    }
                }
            }
            CommentPart::NamedEmote { name } => {
                if let Some(registry) = emotes {
                    if let Some(entry) = registry.get_named(&name) {
                        cursor_x += draw_emote(
                            canvas,
                            &entry,
                            cursor_x,
                            y,
                            emote_height,
                            time_ms,
                            &font_metrics,
                            opacity,
                        );
                    }
                }
            }
            CommentPart::Emoji { key } => {
                if let Some(registry) = emojis {
                    if let Some(entry) = registry.get(&key) {
                        cursor_x += draw_emote(
                            canvas,
                            &entry,
                            cursor_x,
                            y,
                            emote_height,
                            time_ms,
                            &font_metrics,
                            opacity,
                        );
                    }
                }
            }
        }
    }
}

/// インライン画像をテキスト行の視覚的中心に合わせる（ベースライン下端揃えだと上に浮いて見える）。
fn inline_image_top(baseline_y: f32, metrics: &FontMetrics, height: f32) -> f32 {
    let line_center = baseline_y + (metrics.ascent + metrics.descent) * 0.5;
    line_center - height * 0.5
}

fn draw_emote(
    canvas: &Canvas,
    entry: &crate::emote::EmoteEntry,
    x: f32,
    baseline_y: f32,
    target_height: f32,
    time_ms: u64,
    font_metrics: &FontMetrics,
    content_opacity: f32,
) -> f32 {
    if entry.height <= 0 {
        return target_height;
    }
    let image = entry.frame_at(time_ms);
    let scale = target_height / entry.height as f32;
    let draw_width = entry.width as f32 * scale;
    let draw_height = target_height;
    let top = inline_image_top(baseline_y, font_metrics, draw_height);
    let dest = skia_safe::Rect::from_xywh(x, top, draw_width, draw_height);
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_alpha(opacity_alpha_u8(content_opacity));
    canvas.draw_image_rect(image, None, dest, &paint);
    draw_width
}

/// 文字色が明るいときは黒縁、暗いときは白縁（背景との同化を防ぐ）。
fn outline_color_for_fill(fill: Color) -> Color {
    if is_light_color(fill) {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

fn is_light_color(color: Color) -> bool {
    relative_luminance(color) >= 0.5
}

fn relative_luminance(color: Color) -> f32 {
    let r = color.r() as f32 / 255.0;
    let g = color.g() as f32 / 255.0;
    let b = color.b() as f32 / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn text_outline_width(options: &RenderOptions) -> f32 {
    options.outline_width.clamp(3.5, 4.5)
}

fn opacity_alpha_u8(opacity: f32) -> u8 {
    (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn color_with_opacity(color: Color, opacity: f32) -> Color {
    Color::from_argb(
        opacity_alpha_u8(opacity),
        color.r(),
        color.g(),
        color.b(),
    )
}

fn parse_hex_color(hex: &str) -> Color {
    let s = hex.trim_start_matches('#');
    if s.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return Color::from_argb(255, r, g, b);
        }
    }
    Color::WHITE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::plan::ChatComment;

    fn single_comment_plan() -> LayoutPlan {
        LayoutPlan {
            video_width: 64,
            video_height: 64,
            comments: vec![ChatComment {
                id: "1".into(),
                text: "hi".into(),
                parts: vec![CommentPart::Text { text: "hi".into() }],
                color: "#FFFFFF".into(),
                offset_seconds: 0.0,
                expire_seconds: 1.0,
                lane_index: 0,
                lane_y: 36.0,
                width_px: 20.0,
                height_px: 36.0,
                speed_px_per_sec: 64.0,
            }],
        }
    }

    fn render_opts_64() -> RenderOptions {
        RenderOptions {
            width: 64,
            height: 64,
            fps: 30,
            font_size_px: 50.0,
            outline_width: 3.5,
            font_family: "Yu Gothic UI".into(),
            content_opacity: 1.0,
        }
    }

    #[test]
    fn dmk_012_inline_image_centered_on_text_line() {
        let font = load_font(&render_opts_64()).expect("font");
        let (_, metrics) = font.metrics();
        let baseline = 24.0;
        let height = 24.0;
        let top = inline_image_top(baseline, &metrics, height);
        let center = top + height * 0.5;
        let text_center = baseline + (metrics.ascent + metrics.descent) * 0.5;
        assert!((center - text_center).abs() < f32::EPSILON);
    }

    #[test]
    fn dmk_010_effective_render_fps_boosts_for_fast_scroll() {
        assert_eq!(effective_render_fps(60, Some(60.0), 90.0), 120);
        assert_eq!(effective_render_fps(60, Some(60.0), 180.0), 180);
        assert_eq!(effective_render_fps(60, Some(60.0), 1920.0), 240);
        assert_eq!(snap_fps_to_video_multiple(90, 60), 120);
        assert_eq!(snap_fps_to_video_multiple(240, 60), 240);
    }

    #[test]
    fn dmk_008_render_timeline_uses_trim_range() {
        let plan = single_comment_plan();
        let timeline = render_timeline(Some(60.0), Some(180.0), Some(3600.0), &plan);
        assert_eq!(timeline.time_offset_seconds, 60.0);
        assert_eq!(timeline.duration_seconds, 120.0);
    }

    #[test]
    fn dmk_009_normalize_plan_shifts_offsets() {
        let plan = LayoutPlan {
            video_width: 64,
            video_height: 64,
            comments: vec![ChatComment {
                id: "1".into(),
                text: "hi".into(),
                parts: vec![CommentPart::Text { text: "hi".into() }],
                color: "#FFFFFF".into(),
                offset_seconds: 70.0,
                expire_seconds: 80.0,
                lane_index: 0,
                lane_y: 36.0,
                width_px: 20.0,
                height_px: 36.0,
                speed_px_per_sec: 64.0,
            }],
        };
        let normalized = normalize_plan_for_render(
            plan,
            &RenderTimeline {
                duration_seconds: 120.0,
                time_offset_seconds: 60.0,
            },
        );
        assert_eq!(normalized.comments[0].offset_seconds, 10.0);
    }

    #[test]
    fn dmk_005_measure_japanese_text() {
        let opts = render_opts_64();
        let width = measure_text_width("テスト", &opts).unwrap();
        assert!(width > 0.0);
    }

    #[test]
    fn dmk_006_frame_zero_transparent_background() {
        let plan = single_comment_plan();
        let opts = render_opts_64();
        let alpha = sample_pixel_alpha(&plan, &opts, 0, None, None).unwrap();
        assert_eq!(alpha, 0);
    }

    #[test]
    fn dmk_013_content_opacity_reduces_color_alpha() {
        let full = color_with_opacity(Color::WHITE, 1.0);
        let half = color_with_opacity(Color::WHITE, 0.5);
        assert_eq!(full.a(), 255);
        assert_eq!(half.a(), 128);
    }

    #[test]
    fn dmk_015_unpremultiply_rgba_for_ffmpeg_export() {
        let mut half_white_premul = [128u8, 128, 128, 128];
        unpremultiply_rgba_inplace(&mut half_white_premul);
        assert_eq!(half_white_premul, [255, 255, 255, 128]);

        let mut opaque = [200u8, 100, 50, 255];
        unpremultiply_rgba_inplace(&mut opaque);
        assert_eq!(opaque, [200, 100, 50, 255]);

        let mut transparent = [99u8, 88, 77, 0];
        unpremultiply_rgba_inplace(&mut transparent);
        assert_eq!(transparent, [0, 0, 0, 0]);
    }

    #[test]
    fn dmk_014_outline_color_follows_fill_luminance() {
        assert_eq!(outline_color_for_fill(Color::WHITE), Color::BLACK);
        assert_eq!(outline_color_for_fill(Color::BLACK), Color::WHITE);
        assert_eq!(
            outline_color_for_fill(parse_hex_color("#FFFF00")),
            Color::BLACK,
        );
        assert_eq!(
            outline_color_for_fill(parse_hex_color("#000080")),
            Color::WHITE,
        );
    }

    #[test]
    fn dmk_011_render_surface_uses_rgba_byte_order() {
        let mut surface = create_render_surface(1, 1).unwrap();
        let mut paint = Paint::default();
        paint.set_color(Color::from_argb(255, 255, 0, 0));
        surface
            .canvas()
            .draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 1.0, 1.0), &paint);
        let bytes = surface
            .peek_pixels()
            .unwrap()
            .bytes()
            .unwrap()
            .to_vec();
        assert_eq!(&bytes[0..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn dmk_004_render_overlay_writes_file() {
        let plan = single_comment_plan();
        let opts = render_opts_64();
        let path = std::env::temp_dir().join("chatflowx_dmk_004.rgba");
        render_overlay(&plan, &opts, &path, None, None).unwrap();
        assert!(path.exists());
        assert!(std::fs::metadata(&path).unwrap().len() > 0);
        let _ = std::fs::remove_file(path);
    }
}
