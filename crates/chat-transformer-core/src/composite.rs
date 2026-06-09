use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::process::command;
use std::sync::Arc;

use crate::chat::MAX_SMOOTH_RENDER_FPS;
use crate::config::detect_ffmpeg;
use crate::error::{Error, Result};

pub type CompositeProgressFn = Arc<dyn Fn(f64) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct CompositeOptions {
    pub video_path: PathBuf,
    pub overlay_path: PathBuf,
    pub output_path: PathBuf,
    pub ffmpeg_path: Option<PathBuf>,
}

pub fn build_ffmpeg_args(
    video_path: &str,
    overlay_path: &str,
    output_path: &str,
    output_fps: Option<f64>,
) -> Vec<String> {
    let filter_complex = match output_fps.filter(|fps| fps.is_finite() && *fps > 0.0) {
        Some(fps) => {
            let fps_s = format_output_fps(fps);
            format!(
                "[0:v]fps={fps_s}[base];[1:v]setpts=PTS-STARTPTS,fps={fps_s}[ov];[base][ov]overlay=0:0:shortest=1:format=auto[v]"
            )
        }
        None => "[1:v]setpts=PTS-STARTPTS[ov];[0:v][ov]overlay=0:0:shortest=1:format=auto[v]".into(),
    };

    let mut args = vec![
        "-y".into(),
        "-i".into(),
        video_path.into(),
        "-i".into(),
        overlay_path.into(),
        "-filter_complex".into(),
        filter_complex,
        "-map".into(),
        "[v]".into(),
        "-map".into(),
        "0:a?".into(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-crf".into(),
        "20".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ];
    if let Some(fps) = output_fps.filter(|fps| fps.is_finite() && *fps > 0.0) {
        args.push("-r".into());
        args.push(format_output_fps(fps));
    }
    args.extend([
        "-c:a".into(),
        "copy".into(),
        "-movflags".into(),
        "+faststart".into(),
        output_path.into(),
    ]);
    args
}

/// 弾幕オーバーレイの FPS が本編より高いとき、合成出力もその FPS に揃える。
pub fn composite_output_fps(video_fps: Option<f64>, overlay_fps: Option<f64>) -> Option<f64> {
    let video = video_fps.filter(|fps| fps.is_finite() && *fps > 0.0)?;
    let overlay = overlay_fps.filter(|fps| fps.is_finite() && *fps > 0.0)?;
    if overlay > video * 1.01 {
        Some(overlay.min(MAX_SMOOTH_RENDER_FPS as f64))
    } else {
        None
    }
}

fn format_output_fps(fps: f64) -> String {
    if (fps - fps.round()).abs() < 0.01 {
        fps.round().to_string()
    } else {
        format!("{fps}")
    }
}

pub fn composite(
    options: &CompositeOptions,
    on_progress: Option<CompositeProgressFn>,
) -> Result<()> {
    let ffmpeg = options
        .ffmpeg_path
        .clone()
        .or_else(detect_ffmpeg)
        .ok_or_else(|| Error::Ffmpeg {
            message: "ffmpeg not found (vendor/ffmpeg または設定を確認)".into(),
        })?;

    if let Some(parent) = options.output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let overlay_video = if is_chat_rgba(&options.overlay_path)? {
        let temp = options
            .overlay_path
            .with_extension("overlay.webm");
        let rgba_progress = on_progress.as_ref().map(|cb| {
            let cb = Arc::clone(cb);
            Arc::new(move |pct: f64| cb(pct * 0.35)) as CompositeProgressFn
        });
        rgba_overlay_to_video(&ffmpeg, &options.overlay_path, &temp, rgba_progress.as_ref())?;
        temp
    } else {
        options.overlay_path.clone()
    };

    let video_fps = probe_video_fps(&ffmpeg, &options.video_path).ok();
    let overlay_fps = probe_video_fps(&ffmpeg, &overlay_video).ok();
    let output_fps = composite_output_fps(video_fps, overlay_fps);
    let args = build_ffmpeg_args(
        &path_to_string(&options.video_path)?,
        &path_to_string(&overlay_video)?,
        &path_to_string(&options.output_path)?,
        output_fps,
    );

    let duration_seconds =
        composite_duration_seconds(&ffmpeg, &options.video_path, &overlay_video)?;
    let composite_progress = on_progress.as_ref().map(|cb| {
        let cb = Arc::clone(cb);
        let rgba_prefix = if overlay_video != options.overlay_path {
            35.0
        } else {
            0.0
        };
        Arc::new(move |pct: f64| {
            let scaled = rgba_prefix + pct * (100.0 - rgba_prefix) / 100.0;
            cb(scaled);
        }) as CompositeProgressFn
    });

    let stderr = run_ffmpeg_with_progress(
        &ffmpeg,
        &args,
        duration_seconds,
        composite_progress.as_ref(),
    )?;

    if overlay_video != options.overlay_path {
        let _ = std::fs::remove_file(&overlay_video);
    }

    if let Some(stderr) = stderr {
        return Err(Error::Ffmpeg {
            message: if stderr.trim().is_empty() {
                "ffmpeg composite failed".into()
            } else {
                stderr
            },
        });
    }

    if let Some(ref cb) = on_progress {
        cb(100.0);
    }

    Ok(())
}

fn composite_duration_seconds(ffmpeg: &Path, video: &Path, overlay: &Path) -> Result<f64> {
    let video_duration = probe_video_duration(ffmpeg, video).unwrap_or(0.0);
    let overlay_duration = probe_video_duration(ffmpeg, overlay).unwrap_or(0.0);
    let duration = match (video_duration > 0.0, overlay_duration > 0.0) {
        (true, true) => video_duration.min(overlay_duration),
        (true, false) => video_duration,
        (false, true) => overlay_duration,
        (false, false) => {
            return Err(Error::Ffmpeg {
                message: "video duration unavailable for composite progress".into(),
            });
        }
    };
    Ok(duration)
}

pub fn probe_video_duration(ffmpeg: &Path, path: &Path) -> Result<f64> {
    let ffprobe = ffmpeg.with_file_name("ffprobe.exe");
    let ffprobe = if ffprobe.exists() {
        ffprobe
    } else {
        ffmpeg.with_file_name("ffprobe")
    };

    let output = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            path.to_str().unwrap_or(""),
        ])
        .output()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    if !output.status.success() {
        return Err(Error::Ffmpeg {
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Ffmpeg {
            message: "video duration unavailable".into(),
        });
    }
    text.parse::<f64>().map_err(|_| Error::Ffmpeg {
        message: format!("invalid video duration: {text}"),
    })
}

pub fn parse_ffmpeg_progress_out_time_ms(line: &str) -> Option<u64> {
    line.strip_prefix("out_time_ms=")
        .and_then(|value| value.trim().parse().ok())
}

/// FFmpeg を実行し stderr の `-progress pipe:2` 出力から進捗を報告する。
/// 成功時は `None`、失敗時は stderr 全文を返す。
fn run_ffmpeg_with_progress(
    ffmpeg: &Path,
    args: &[String],
    duration_seconds: f64,
    on_progress: Option<&CompositeProgressFn>,
) -> Result<Option<String>> {
    let mut cmd_args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-nostats".to_string(),
        "-progress".to_string(),
        "pipe:2".to_string(),
    ];
    cmd_args.extend_from_slice(args);

    let mut child = command(ffmpeg)
        .args(&cmd_args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    let stderr = child.stderr.take().ok_or_else(|| Error::Ffmpeg {
        message: "failed to open ffmpeg stderr".into(),
    })?;
    let duration_ms = (duration_seconds * 1000.0).max(1.0);
    let progress_cb = on_progress.cloned();

    let stderr_handle = std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        let mut stderr_text = String::new();
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if let Some(out_ms) = parse_ffmpeg_progress_out_time_ms(&line) {
                if let Some(ref cb) = progress_cb {
                    let pct = (out_ms as f64 / duration_ms * 100.0).clamp(0.0, 99.0);
                    cb(pct);
                }
            }
            stderr_text.push_str(&line);
            stderr_text.push('\n');
        }
        stderr_text
    });

    let status = child.wait().map_err(|e| Error::Ffmpeg {
        message: e.to_string(),
    })?;
    let stderr_text = stderr_handle.join().unwrap_or_default();

    if status.success() {
        Ok(None)
    } else {
        Ok(Some(stderr_text))
    }
}

pub fn probe_video_stream_count(ffmpeg: &Path, path: &Path) -> Result<u32> {
    let ffprobe = ffmpeg.with_file_name("ffprobe.exe");
    let ffprobe = if ffprobe.exists() {
        ffprobe
    } else {
        ffmpeg.with_file_name("ffprobe")
    };

    let output = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
            path.to_str().unwrap_or(""),
        ])
        .output()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    if !output.status.success() {
        return Err(Error::Ffmpeg {
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let count = text.lines().filter(|l| !l.trim().is_empty()).count() as u32;
    Ok(count.max(1))
}

pub fn probe_video_fps(ffmpeg: &Path, path: &Path) -> Result<f64> {
    let ffprobe = ffmpeg.with_file_name("ffprobe.exe");
    let ffprobe = if ffprobe.exists() {
        ffprobe
    } else {
        ffmpeg.with_file_name("ffprobe")
    };

    let output = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=avg_frame_rate",
            "-of",
            "csv=p=0",
            path.to_str().unwrap_or(""),
        ])
        .output()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    if !output.status.success() {
        return Err(Error::Ffmpeg {
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    parse_ffprobe_fps(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_ffprobe_fps(text: &str) -> Result<f64> {
    let text = text.trim();
    if text.is_empty() || text == "0/0" {
        return Err(Error::Ffmpeg {
            message: "video frame rate unavailable".into(),
        });
    }
    if let Some((num, den)) = text.split_once('/') {
        let num: f64 = num
            .parse()
            .map_err(|_| Error::Ffmpeg {
                message: format!("invalid frame rate: {text}"),
            })?;
        let den: f64 = den
            .parse()
            .map_err(|_| Error::Ffmpeg {
                message: format!("invalid frame rate: {text}"),
            })?;
        if den <= 0.0 {
            return Err(Error::Ffmpeg {
                message: format!("invalid frame rate: {text}"),
            });
        }
        return Ok(num / den);
    }
    text.parse::<f64>().map_err(|_| Error::Ffmpeg {
        message: format!("invalid frame rate: {text}"),
    })
}

pub fn probe_has_video_stream(ffmpeg: &Path, path: &Path) -> Result<bool> {
    let ffprobe = ffmpeg.with_file_name("ffprobe.exe");
    let ffprobe = if ffprobe.exists() {
        ffprobe
    } else {
        ffmpeg.with_file_name("ffprobe")
    };

    let output = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
            path.to_str().unwrap_or(""),
        ])
        .output()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    Ok(output.status.success() && !output.stdout.is_empty())
}

pub fn probe_has_audio(ffmpeg: &Path, path: &Path) -> Result<bool> {
    let ffprobe = ffmpeg.with_file_name("ffprobe.exe");
    let ffprobe = if ffprobe.exists() {
        ffprobe
    } else {
        ffmpeg.with_file_name("ffprobe")
    };

    let output = command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
            path.to_str().unwrap_or(""),
        ])
        .output()
        .map_err(|e| Error::Ffmpeg {
            message: e.to_string(),
        })?;

    Ok(output.status.success() && !output.stdout.is_empty())
}

fn is_chat_rgba(path: &Path) -> Result<bool> {
    if matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("webm" | "mov" | "mkv" | "mp4")
    ) {
        return Ok(false);
    }

    let mut file = std::fs::File::open(path)?;
    let mut magic = [0u8; 10];
    let read = file.read(&mut magic)?;
    Ok(read >= 10 && magic == *b"CHAT_RGBA1")
}

fn rgba_overlay_to_video(
    ffmpeg: &Path,
    rgba_path: &Path,
    output: &Path,
    on_progress: Option<&CompositeProgressFn>,
) -> Result<()> {
    let file = std::fs::File::open(rgba_path)?;
    let mut reader = BufReader::new(file);
    let mut magic = String::new();
    reader.read_line(&mut magic)?;
    if magic.trim() != "CHAT_RGBA1" {
        return Err(Error::Other("invalid chat rgba file".into()));
    }

    let mut width = String::new();
    let mut height = String::new();
    let mut fps = String::new();
    let mut frame_count = String::new();
    reader.read_line(&mut width)?;
    reader.read_line(&mut height)?;
    reader.read_line(&mut fps)?;
    reader.read_line(&mut frame_count)?;

    let width: u32 = width.trim().parse().map_err(|_| Error::Other("bad width".into()))?;
    let height: u32 = height
        .trim()
        .parse()
        .map_err(|_| Error::Other("bad height".into()))?;
    let fps: u32 = fps.trim().parse().map_err(|_| Error::Other("bad fps".into()))?;
    let frame_count: u32 = frame_count
        .trim()
        .parse()
        .map_err(|_| Error::Other("bad frame count".into()))?;

    let frame_bytes = (width as usize) * (height as usize) * 4;

    let mut child = command(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            crate::chat::frame_pix_fmt(),
            "-s",
            &format!("{width}x{height}"),
            "-r",
            &fps.to_string(),
            "-i",
            "pipe:0",
            "-c:v",
            "libvpx-vp9",
            "-pix_fmt",
            "yuva420p",
            output.to_str().unwrap_or("overlay.webm"),
        ])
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
    {
        use std::io::{Read, Write};
        let mut frame = vec![0u8; frame_bytes];
        for index in 0..frame_count {
            reader.read_exact(&mut frame).map_err(|e| Error::Ffmpeg {
                message: e.to_string(),
            })?;
            stdin.write_all(&frame).map_err(|e| Error::Ffmpeg {
                message: e.to_string(),
            })?;
            if let Some(cb) = on_progress {
                cb(((index + 1) as f64 / frame_count as f64) * 100.0);
            }
        }
    }
    drop(stdin);

    let output_wait = child.wait_with_output().map_err(|e| Error::Ffmpeg {
        message: e.to_string(),
    })?;

    if !output_wait.status.success() {
        return Err(Error::Ffmpeg {
            message: String::from_utf8_lossy(&output_wait.stderr).into_owned(),
        });
    }

    Ok(())
}

fn path_to_string(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_string)
        .ok_or_else(|| Error::Other(format!("invalid path: {}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::detect_ffmpeg;

    #[test]
    fn cmp_010_binary_webm_is_not_chat_rgba() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overlay.webm");
        std::fs::write(&path, [0x1A, 0x45, 0xDF, 0xA3, 0u8]).unwrap();
        assert!(!is_chat_rgba(&path).unwrap());
    }

    #[test]
    fn cmp_011_chat_rgba_magic_detected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overlay.rgba");
        std::fs::write(&path, b"CHAT_RGBA1\n").unwrap();
        assert!(is_chat_rgba(&path).unwrap());
    }

    #[test]
    fn cmp_001_build_ffmpeg_args_contains_overlay() {
        let args = build_ffmpeg_args("video.mp4", "overlay.mov", "out.mp4", None);
        let joined = args.join(" ");
        assert!(joined.contains("overlay"));
        assert!(joined.contains("shortest=1"));
        assert!(joined.contains("setpts=PTS-STARTPTS"));
        assert!(joined.contains("-c:a copy"));
    }

    #[test]
    fn cmp_014_build_ffmpeg_args_upsamples_when_high_overlay_fps() {
        let args = build_ffmpeg_args("video.mp4", "overlay.mov", "out.mp4", Some(120.0));
        let joined = args.join(" ");
        assert!(joined.contains("[0:v]fps=120"));
        assert!(joined.contains("fps=120[ov]"));
        assert!(joined.contains("-r 120"));
    }

    #[test]
    fn cmp_015_composite_output_fps_when_overlay_is_higher() {
        assert_eq!(composite_output_fps(Some(60.0), Some(120.0)), Some(120.0));
        assert_eq!(composite_output_fps(Some(60.0), Some(60.0)), None);
        assert_eq!(composite_output_fps(Some(60.0), Some(300.0)), Some(240.0));
    }

    #[test]
    fn cmp_012_parse_ffprobe_fps_fraction() {
        assert!((parse_ffprobe_fps("60/1").unwrap() - 60.0).abs() < f64::EPSILON);
        let fps = parse_ffprobe_fps("30000/1001").unwrap();
        assert!((fps - 29.97002997002997).abs() < 0.0001);
    }

    #[test]
    fn cmp_013_parse_ffmpeg_progress_out_time_ms() {
        assert_eq!(
            parse_ffmpeg_progress_out_time_ms("out_time_ms=1500000"),
            Some(1_500_000)
        );
        assert_eq!(parse_ffmpeg_progress_out_time_ms("progress=continue"), None);
    }

    fn ffmpeg_or_skip() -> Option<PathBuf> {
        detect_ffmpeg()
    }

    fn make_test_video(ffmpeg: &Path, path: &Path, with_audio: bool) {
        let status = if with_audio {
            command(ffmpeg)
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=64x64:d=1",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=f=440:d=1",
                    "-shortest",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "aac",
                    path.to_str().unwrap(),
                ])
                .status()
        } else {
            command(ffmpeg)
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=64x64:d=1",
                    "-c:v",
                    "libx264",
                    path.to_str().unwrap(),
                ])
                .status()
        };
        assert!(status.unwrap().success());
    }

    fn make_test_overlay_rgba(path: &Path) {
        use crate::chat::{render_overlay, ChatComment, LayoutPlan, RenderOptions};

        let plan = LayoutPlan {
            video_width: 64,
            video_height: 64,
            comments: vec![ChatComment {
                id: "1".into(),
                text: "x".into(),
                parts: vec![crate::chat::CommentPart::Text { text: "x".into() }],
                color: "#FF0000".into(),
                offset_seconds: 0.0,
                expire_seconds: 1.0,
                lane_index: 0,
                lane_y: 36.0,
                width_px: 10.0,
                height_px: 24.0,
                speed_px_per_sec: 64.0,
            }],
        };
        let opts = RenderOptions {
            width: 64,
            height: 64,
            fps: 30,
            font_size_px: 24.0,
            ..Default::default()
        };
        render_overlay(&plan, &opts, path, None, None).unwrap();
    }

    #[test]
    fn cmp_002_composite_produces_mp4() {
        let Some(ffmpeg) = ffmpeg_or_skip() else {
            return;
        };

        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("video.mp4");
        let overlay = dir.path().join("overlay.rgba");
        let output = dir.path().join("out.mp4");
        make_test_video(&ffmpeg, &video, false);
        make_test_overlay_rgba(&overlay);

        composite(
            &CompositeOptions {
                video_path: video,
                overlay_path: overlay,
                output_path: output.clone(),
                ffmpeg_path: Some(ffmpeg.clone()),
            },
            None,
        )
        .unwrap();

        assert!(output.exists());
        assert_eq!(probe_video_stream_count(&ffmpeg, &output).unwrap(), 1);
    }

    #[test]
    fn cmp_003_composite_preserves_audio() {
        let Some(ffmpeg) = ffmpeg_or_skip() else {
            return;
        };

        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("video.mp4");
        let overlay = dir.path().join("overlay.rgba");
        let output = dir.path().join("out.mp4");
        make_test_video(&ffmpeg, &video, true);
        make_test_overlay_rgba(&overlay);

        composite(
            &CompositeOptions {
                video_path: video,
                overlay_path: overlay,
                output_path: output.clone(),
                ffmpeg_path: Some(ffmpeg.clone()),
            },
            None,
        )
        .unwrap();

        assert!(probe_has_audio(&ffmpeg, &output).unwrap());
    }

    #[test]
    fn cmp_004_composite_failure_keeps_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("video.mp4");
        let overlay = dir.path().join("overlay.rgba");
        std::fs::write(&video, b"not a video").unwrap();
        std::fs::write(&overlay, b"not overlay").unwrap();

        let result = composite(
            &CompositeOptions {
                video_path: video.clone(),
                overlay_path: overlay.clone(),
                output_path: dir.path().join("out.mp4"),
                ffmpeg_path: Some(PathBuf::from("ffmpeg-does-not-exist")),
            },
            None,
        );

        assert!(result.is_err());
        assert!(video.exists());
        assert!(overlay.exists());
    }
}
