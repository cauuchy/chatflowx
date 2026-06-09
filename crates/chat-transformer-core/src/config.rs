use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::oauth::normalize_oauth_token;

const VENDOR_FFMPEG_REL: &str = "vendor/ffmpeg/win-x64/ffmpeg.exe";
const BUNDLE_FFMPEG_REL: &str = "ffmpeg/ffmpeg.exe";

pub const DEFAULT_FONT_FAMILY: &str = "MS Gothic";
pub const DEFAULT_FONT_SIZE_PX: u32 = 50;
pub const DEFAULT_FONT_COLOR: &str = "#FFFFFF";
pub const DEFAULT_COMMENT_OPACITY: f64 = 1.0;
pub const DEFAULT_VIDEO_WIDTH_PX: u32 = 1920;
pub const DEFAULT_SCROLL_TRAVERSE_SECONDS: f64 = 5.0;
pub const DEFAULT_SCROLL_SPEED_PX_SEC: u32 = 180;
pub const MIN_SCROLL_SPEED_PX_SEC: u32 = 20;
pub const MAX_SCROLL_SPEED_PX_SEC: u32 = 2000;
pub const MIN_SCROLL_TRAVERSE_SECONDS: f64 = 1.0;
pub const MAX_SCROLL_TRAVERSE_SECONDS: f64 = 96.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    #[serde(default = "default_download_threads")]
    pub download_threads: u32,
    #[serde(default)]
    pub ffmpeg_path: Option<String>,
    #[serde(default)]
    pub work_directory: Option<PathBuf>,
    #[serde(default)]
    pub oauth_token: Option<String>,
    #[serde(default = "default_font_family", alias = "font_path")]
    pub font_family: Option<String>,
    #[serde(default = "default_font_size_px")]
    pub font_size_px: u32,
    #[serde(default = "default_font_color")]
    pub font_color: String,
    /// テキスト・エモート・絵文字の描画透明度（0.0〜1.0）。
    #[serde(default = "default_comment_opacity")]
    pub comment_opacity: f64,
    #[serde(default = "default_scroll_traverse_seconds")]
    pub scroll_traverse_seconds: f64,
    /// カンマ区切り。本文に含まれるコメントは描画しない。
    #[serde(default)]
    pub ng_words: String,
}

fn default_download_threads() -> u32 {
    4
}

fn default_font_family() -> Option<String> {
    Some(DEFAULT_FONT_FAMILY.into())
}

fn default_font_size_px() -> u32 {
    DEFAULT_FONT_SIZE_PX
}

fn default_font_color() -> String {
    DEFAULT_FONT_COLOR.into()
}

fn default_comment_opacity() -> f64 {
    DEFAULT_COMMENT_OPACITY
}

pub fn normalize_comment_opacity(opacity: f64) -> f64 {
    if !opacity.is_finite() {
        return default_comment_opacity();
    }
    opacity.clamp(0.0, 1.0)
}

fn default_scroll_traverse_seconds() -> f64 {
    DEFAULT_SCROLL_TRAVERSE_SECONDS
}

pub fn scroll_traverse_seconds_from_speed(speed_px_sec: u32, video_width: u32) -> f64 {
    let speed = speed_px_sec.clamp(MIN_SCROLL_SPEED_PX_SEC, MAX_SCROLL_SPEED_PX_SEC).max(1);
    video_width as f64 / speed as f64
}

pub fn scroll_speed_px_sec_from_traverse(traverse_seconds: f64, video_width: u32) -> f64 {
    let traverse = normalize_scroll_traverse_seconds(traverse_seconds);
    video_width as f64 / traverse
}

pub fn normalize_scroll_traverse_seconds(seconds: f64) -> f64 {
    if seconds <= 0.0 {
        return default_scroll_traverse_seconds();
    }
    seconds.clamp(MIN_SCROLL_TRAVERSE_SECONDS, MAX_SCROLL_TRAVERSE_SECONDS)
}

pub fn normalize_font_color(color: &str) -> String {
    let trimmed = color.trim();
    if trimmed.is_empty() {
        return default_font_color();
    }
    let upper = trimmed.to_uppercase();
    if upper.len() == 7 && upper.starts_with('#') && upper[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return upper;
    }
    if upper.len() == 4 && upper.starts_with('#') && upper[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        let r = upper.chars().nth(1).unwrap();
        let g = upper.chars().nth(2).unwrap();
        let b = upper.chars().nth(3).unwrap();
        return format!("#{r}{r}{g}{g}{b}{b}");
    }
    default_font_color()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            download_threads: default_download_threads(),
            ffmpeg_path: None,
            work_directory: None,
            oauth_token: None,
            font_family: default_font_family(),
            font_size_px: default_font_size_px(),
            font_color: default_font_color(),
            comment_opacity: default_comment_opacity(),
            scroll_traverse_seconds: default_scroll_traverse_seconds(),
            ng_words: String::new(),
        }
    }
}

impl AppSettings {
    pub fn normalized(mut self) -> Self {
        self.oauth_token = normalize_oauth_token(self.oauth_token.take());
        if self
            .font_family
            .as_ref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
        {
            self.font_family = default_font_family();
        }
        if self.font_size_px == 0 {
            self.font_size_px = default_font_size_px();
        }
        self.font_size_px = self.font_size_px.clamp(8, 96);
        self.font_color = normalize_font_color(&self.font_color);
        self.comment_opacity = normalize_comment_opacity(self.comment_opacity);
        self.scroll_traverse_seconds =
            normalize_scroll_traverse_seconds(self.scroll_traverse_seconds);
        self
    }
}

pub fn load(path: impl AsRef<Path>) -> Result<AppSettings> {
    let text = fs::read_to_string(path)?;
    let raw: toml::Table = toml::from_str(&text)?;
    let mut settings: AppSettings = toml::from_str(&text)?;
    if raw.get("scroll_traverse_seconds").is_none() {
        if let Some(speed) = raw
            .get("scroll_speed_px_sec")
            .and_then(|value| value.as_integer())
        {
            if speed > 0 {
                settings.scroll_traverse_seconds =
                    scroll_traverse_seconds_from_speed(speed as u32, DEFAULT_VIDEO_WIDTH_PX);
            }
        }
    }
    Ok(settings.normalized())
}

pub fn save(path: impl AsRef<Path>, settings: &AppSettings) -> Result<()> {
    let text = toml::to_string_pretty(settings)?;
    fs::write(path, text)?;
    Ok(())
}

pub fn bundled_ffmpeg_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if p.is_file() && !paths.contains(&p) {
            paths.push(p);
        }
    };

    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            push_unique(ancestor.join(VENDOR_FFMPEG_REL));
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            push_unique(ancestor.join(VENDOR_FFMPEG_REL));
            push_unique(ancestor.join(BUNDLE_FFMPEG_REL));
            push_unique(ancestor.join("resources").join(BUNDLE_FFMPEG_REL));
        }
    }

    paths
}

pub fn detect_ffmpeg() -> Option<PathBuf> {
    for path in bundled_ffmpeg_paths() {
        if ffmpeg_responds(&path) {
            return Some(path);
        }
    }

    if ffmpeg_responds("ffmpeg") {
        return Some(PathBuf::from("ffmpeg"));
    }

    #[cfg(windows)]
    if let Some(path) = detect_ffmpeg_winget() {
        if ffmpeg_responds(&path) {
            return Some(path);
        }
    }

    None
}

pub fn resolve_ffmpeg_path(
    user_setting: Option<&str>,
    resource_hint: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(setting) = user_setting.filter(|s| !s.is_empty()) {
        let path = PathBuf::from(setting);
        if ffmpeg_responds(&path) {
            return Some(path);
        }
    }

    if let Some(hint) = resource_hint {
        if hint.is_file() && ffmpeg_responds(hint) {
            return Some(hint.to_path_buf());
        }
    }

    detect_ffmpeg()
}

fn ffmpeg_responds(path: impl AsRef<Path>) -> bool {
    crate::process::command(path.as_ref())
        .arg("-version")
        .output()
        .ok()
        .is_some_and(|o| o.status.success())
}

#[cfg(windows)]
fn detect_ffmpeg_winget() -> Option<PathBuf> {
    let packages = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft/WinGet/Packages"))?;
    let entries = std::fs::read_dir(packages).ok()?;
    for entry in entries.flatten() {
        let root = entry.path();
        let name = root.file_name()?.to_string_lossy();
        if !name.starts_with("Gyan.FFmpeg") {
            continue;
        }
        let children = std::fs::read_dir(&root).ok()?;
        for child in children.flatten() {
            let candidate = child.path().join("bin/ffmpeg.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn detect_ffmpeg_winget() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn cfg_001_defaults() {
        let s = AppSettings::default();
        assert_eq!(s.download_threads, 4);
        assert!(s.ffmpeg_path.is_none());
        assert_eq!(s.font_family.as_deref(), Some(DEFAULT_FONT_FAMILY));
        assert_eq!(s.font_size_px, DEFAULT_FONT_SIZE_PX);
        assert_eq!(s.font_color, DEFAULT_FONT_COLOR);
        assert!((s.comment_opacity - DEFAULT_COMMENT_OPACITY).abs() < f64::EPSILON);
        assert!(
            (s.scroll_traverse_seconds - default_scroll_traverse_seconds()).abs() < f64::EPSILON
        );
    }

    #[test]
    fn cfg_008_scroll_speed_converts_from_traverse() {
        let speed = scroll_speed_px_sec_from_traverse(10.0, DEFAULT_VIDEO_WIDTH_PX);
        assert!((speed - 192.0).abs() < f64::EPSILON);
    }

    #[test]
    fn cfg_009_load_migrates_legacy_scroll_speed_px_sec() {
        let file = NamedTempFile::new().unwrap();
        std::fs::write(
            file.path(),
            r#"
download_threads = 4
scroll_speed_px_sec = 180
"#,
        )
        .unwrap();
        let loaded = load(file.path()).unwrap();
        assert!(
            (loaded.scroll_traverse_seconds - default_scroll_traverse_seconds()).abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn cfg_006_font_path_alias_deserializes_to_font_family() {
        let settings: AppSettings = toml::from_str(
            r#"
download_threads = 4
font_path = "Meiryo"
"#,
        )
        .unwrap();
        assert_eq!(settings.font_family.as_deref(), Some("Meiryo"));
    }

    #[test]
    fn cfg_007_normalize_font_color_expands_short_hex() {
        assert_eq!(normalize_font_color("#fff"), "#FFFFFF");
    }

    #[test]
    fn cfg_010_normalize_comment_opacity_clamps() {
        assert!((normalize_comment_opacity(1.5) - 1.0).abs() < f64::EPSILON);
        assert!((normalize_comment_opacity(-0.2) - 0.0).abs() < f64::EPSILON);
        assert!((normalize_comment_opacity(f64::NAN) - DEFAULT_COMMENT_OPACITY).abs() < f64::EPSILON);
    }

    #[test]
    fn cfg_004_bundled_vendor_exists_in_workspace() {
        let vendor = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/ffmpeg/win-x64/ffmpeg.exe");
        if vendor.is_file() {
            assert!(
                bundled_ffmpeg_paths()
                    .iter()
                    .any(|p| p.ends_with("vendor/ffmpeg/win-x64/ffmpeg.exe")),
                "bundled vendor ffmpeg should be discoverable"
            );
            assert!(detect_ffmpeg().is_some());
        }
    }

    #[test]
    #[cfg(windows)]
    fn cfg_003_detect_ffmpeg_finds_winget_install() {
        let vendor = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/ffmpeg/win-x64/ffmpeg.exe");
        if vendor.is_file() {
            return;
        }
        if std::env::var_os("PATH")
            .is_some_and(|p| String::from_utf8_lossy(p.as_encoded_bytes()).contains("Gyan.FFmpeg"))
        {
            return;
        }
        let found = detect_ffmpeg();
        if detect_ffmpeg_winget().is_some() {
            assert!(found.is_some(), "winget FFmpeg should be detected");
        }
    }

    #[test]
    fn cfg_005_oauth_normalized_to_none_when_empty() {
        let settings = AppSettings {
            oauth_token: Some("   ".into()),
            ..Default::default()
        }
        .normalized();
        assert_eq!(settings.oauth_token, None);
    }

    #[test]
    fn cfg_002_roundtrip() {
        let file = NamedTempFile::new().unwrap();
        let settings = AppSettings {
            oauth_token: Some("token".into()),
            ..Default::default()
        };
        save(file.path(), &settings).unwrap();
        let loaded = load(file.path()).unwrap();
        assert_eq!(loaded, settings);
    }
}
