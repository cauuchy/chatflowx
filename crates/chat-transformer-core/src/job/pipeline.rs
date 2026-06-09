use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

use crate::chat_log::{deserialize, fetch_chat, ChatFetchOptions, ChatProgressFn, DeserializeOptions};
use crate::composite::{
    composite, probe_has_video_stream, probe_video_fps, CompositeOptions, CompositeProgressFn,
};
use crate::config::detect_ffmpeg;
use crate::chat::{
    plan, render_overlay_video, render_timeline, LayoutOptions, RenderOptions, RenderProgressFn,
};
use crate::emoji::{collect_emoji_keys, load_emoji_registry};
use crate::emote::load_emote_registry;
use crate::error::Result;
use crate::job::orchestrator::{JobOptions, RunResult};
use crate::job::progress::{overall_percent, ProgressSnapshot, ProgressThrottle};
use crate::job::state::{JobPhase, JobStatus};
use crate::video::{fetch_video, VideoFetchOptions, VideoProgressFn};

#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub vod_id: u64,
    pub vod_length_seconds: Option<f64>,
    pub gql_base_url: String,
    pub playlist_base_url: String,
    pub video_quality: String,
    pub layout: LayoutOptions,
    pub render: RenderOptions,
    pub ffmpeg_path: Option<PathBuf>,
    pub oauth: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PipelineProgress {
    pub phase: JobPhase,
    pub video_percent: f64,
    pub chat_percent: f64,
    pub render_percent: f64,
    pub composite_percent: f64,
    pub status_message: String,
}

impl PipelineProgress {
    pub fn overall_percent(&self) -> f64 {
        overall_percent(&ProgressSnapshot {
            video_percent: self.video_percent,
            chat_percent: self.chat_percent,
            render_percent: self.render_percent,
            composite_percent: self.composite_percent,
            phase: self.phase,
        })
    }
}

pub type ProgressCallback = Arc<dyn Fn(PipelineProgress) + Send + Sync>;

pub async fn run_pipeline(
    client: &reqwest::Client,
    job: JobOptions,
    config: PipelineConfig,
) -> Result<RunResult> {
    run_pipeline_with_progress(client, job, config, CancellationToken::new(), None).await
}

pub async fn run_pipeline_with_progress(
    client: &reqwest::Client,
    job: JobOptions,
    config: PipelineConfig,
    cancel: CancellationToken,
    on_progress: Option<ProgressCallback>,
) -> Result<RunResult> {
    let mut throttle = ProgressThrottle::new(10);
    let mut throttled_emit = |snap: PipelineProgress| {
        if let Some(ref cb) = on_progress {
            if throttle.should_emit(std::time::Instant::now()) {
                cb(snap);
            }
        }
    };
    let force_emit = |snap: PipelineProgress| {
        if let Some(ref cb) = on_progress {
            cb(snap);
        }
    };
    let _ = &mut throttled_emit;

    cancel.check_cancelled()?;
    std::fs::create_dir_all(&job.work_dir)?;

    let video_path = job.work_dir.join("video.mp4");
    let chat_path = job.work_dir.join("chat.json");
    let chat_video_path = job.work_dir.join("chat.mp4");
    let layout_path = job.work_dir.join("layout.json");

    let fetch_pct = Arc::new(Mutex::new((0.0_f64, 0.0_f64)));

    let progress_cb = on_progress.clone();
    let video_progress: Option<VideoProgressFn> = progress_cb.as_ref().map(|cb| {
        let cb = cb.clone();
        let fetch_pct = Arc::clone(&fetch_pct);
        Arc::new(move |pct: f64| {
            let mut guard = fetch_pct.lock().unwrap();
            guard.0 = pct;
            cb(PipelineProgress {
                phase: JobPhase::FetchParallel,
                video_percent: pct,
                chat_percent: guard.1,
                render_percent: 0.0,
                composite_percent: 0.0,
                status_message: "動画をダウンロード中…".into(),
            });
        }) as VideoProgressFn
    });

    let progress_cb2 = on_progress.clone();
    let chat_progress: Option<ChatProgressFn> = progress_cb2.as_ref().map(|cb| {
        let cb = cb.clone();
        let fetch_pct = Arc::clone(&fetch_pct);
        Arc::new(move |pct: f64| {
            let mut guard = fetch_pct.lock().unwrap();
            guard.1 = pct;
            cb(PipelineProgress {
                phase: JobPhase::FetchParallel,
                video_percent: guard.0,
                chat_percent: pct,
                render_percent: 0.0,
                composite_percent: 0.0,
                status_message: "チャットをダウンロード中…".into(),
            });
        }) as ChatProgressFn
    });

    force_emit(PipelineProgress {
        phase: JobPhase::FetchParallel,
        video_percent: 0.0,
        chat_percent: 0.0,
        render_percent: 0.0,
        composite_percent: 0.0,
        status_message: "ダウンロードを開始…".into(),
    });

    let (video_res, chat_res) = tokio::join!(
        fetch_video(
            client,
            VideoFetchOptions {
                vod_id: config.vod_id,
                output_path: video_path.clone(),
                gql_base_url: config.gql_base_url.clone(),
                playlist_base_url: config.playlist_base_url.clone(),
                quality: config.video_quality.clone(),
                trim_start: job.trim_beginning,
                trim_end: job.trim_ending,
                oauth: config.oauth.clone(),
                ffmpeg_path: config.ffmpeg_path.clone(),
                ..Default::default()
            },
            video_progress,
        ),
        fetch_chat(
            client,
            ChatFetchOptions {
                vod_id: config.vod_id,
                output_path: chat_path.clone(),
                gql_base_url: config.gql_base_url.clone(),
                vod_length_seconds: config.vod_length_seconds,
                trim_start: job.trim_beginning,
                trim_end: job.trim_ending,
                oauth: config.oauth.clone(),
                ..Default::default()
            },
            chat_progress,
        )
    );

    cancel.check_cancelled()?;
    video_res?;
    chat_res?;

    let ffmpeg = config
        .ffmpeg_path
        .clone()
        .or_else(detect_ffmpeg)
        .ok_or_else(|| crate::error::Error::Ffmpeg {
            message: "ffmpeg not found (vendor/ffmpeg または設定を確認)".into(),
        })?;
    if !probe_has_video_stream(&ffmpeg, &video_path)? {
        return Err(crate::error::Error::Other(
            "video.mp4 に映像ストリームがありません。ダウンロード結果を確認してください".into(),
        ));
    }

    force_emit(PipelineProgress {
        phase: JobPhase::FetchParallel,
        video_percent: 100.0,
        chat_percent: 100.0,
        render_percent: 0.0,
        composite_percent: 0.0,
        status_message: "ダウンロード完了".into(),
    });

    cancel.check_cancelled()?;
    force_emit(PipelineProgress {
        phase: JobPhase::Plan,
        video_percent: 100.0,
        chat_percent: 100.0,
        render_percent: 0.0,
        composite_percent: 0.0,
        status_message: "チャットレイアウトを計算中…".into(),
    });

    let chat_root = deserialize(
        &chat_path,
        DeserializeOptions {
            trim_start: job.trim_beginning,
            trim_end: job.trim_ending,
            ..Default::default()
        },
    )?;

    let emote_cache_dir = job.work_dir.join("emotes");
    let emoji_cache_dir = job.work_dir.join("emojis").join("noto-color");
    let emoji_keys = collect_emoji_keys(&chat_root.comments);
    let (emote_registry, emoji_registry) = tokio::join!(
        load_emote_registry(client, &chat_root, &emote_cache_dir),
        load_emoji_registry(client, &emoji_cache_dir, emoji_keys),
    );
    let emote_registry = emote_registry?;
    let emoji_registry = emoji_registry?;

    let layout_plan = plan(&chat_root.comments, &config.layout, Some(&emote_registry));
    if layout_plan.comments.len() <= 50_000 {
        std::fs::write(
            &layout_path,
            serde_json::to_string_pretty(&layout_plan)?,
        )?;
    }

    cancel.check_cancelled()?;
    force_emit(PipelineProgress {
        phase: JobPhase::RenderOverlay,
        video_percent: 100.0,
        chat_percent: 100.0,
        render_percent: 0.0,
        composite_percent: 0.0,
        status_message: "チャットをレンダリング中…".into(),
    });

    let render_timeline = render_timeline(
        job.trim_beginning,
        job.trim_ending,
        config.vod_length_seconds,
        &layout_plan,
    );
    let render_progress: Option<RenderProgressFn> = on_progress.as_ref().map(|cb| {
        let cb = cb.clone();
        Arc::new(move |pct: f64| {
            cb(PipelineProgress {
                phase: JobPhase::RenderOverlay,
                video_percent: 100.0,
                chat_percent: 100.0,
                render_percent: pct,
                composite_percent: 0.0,
                status_message: "チャットをレンダリング中…".into(),
            });
        }) as RenderProgressFn
    });

    let video_fps = probe_video_fps(&ffmpeg, &video_path).ok();
    render_overlay_video(
        &layout_plan,
        &config.render,
        &render_timeline,
        &chat_video_path,
        config.ffmpeg_path.as_deref(),
        video_fps,
        render_progress,
        Some(&emote_registry),
        Some(&emoji_registry),
        Some(&cancel),
    )?;

    force_emit(PipelineProgress {
        phase: JobPhase::RenderOverlay,
        video_percent: 100.0,
        chat_percent: 100.0,
        render_percent: 100.0,
        composite_percent: 0.0,
        status_message: "レンダリング完了".into(),
    });

    cancel.check_cancelled()?;
    force_emit(PipelineProgress {
        phase: JobPhase::Composite,
        video_percent: 100.0,
        chat_percent: 100.0,
        render_percent: 100.0,
        composite_percent: 0.0,
        status_message: "動画を合成中…".into(),
    });

    let composite_progress: Option<CompositeProgressFn> = on_progress.as_ref().map(|cb| {
        let cb = cb.clone();
        Arc::new(move |pct: f64| {
            cb(PipelineProgress {
                phase: JobPhase::Composite,
                video_percent: 100.0,
                chat_percent: 100.0,
                render_percent: 100.0,
                composite_percent: pct,
                status_message: "動画を合成中…".into(),
            });
        }) as CompositeProgressFn
    });

    if let Err(e) = composite(
        &CompositeOptions {
            video_path,
            overlay_path: chat_video_path,
            output_path: job.output_path.clone(),
            ffmpeg_path: config.ffmpeg_path.clone(),
        },
        composite_progress,
    ) {
        return Err(e);
    }

    force_emit(PipelineProgress {
        phase: JobPhase::Composite,
        video_percent: 100.0,
        chat_percent: 100.0,
        render_percent: 100.0,
        composite_percent: 100.0,
        status_message: "完了".into(),
    });

    Ok(RunResult {
        status: JobStatus::Done,
        work_dir: job.work_dir,
        output_path: job.output_path,
    })
}

trait CancelCheck {
    fn check_cancelled(&self) -> Result<()>;
}

impl CancelCheck for CancellationToken {
    fn check_cancelled(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(crate::error::Error::Job {
                message: "cancelled".into(),
            })
        } else {
            Ok(())
        }
    }
}
