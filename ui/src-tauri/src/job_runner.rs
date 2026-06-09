use std::path::PathBuf;

use std::sync::Arc;



use chat_transformer_core::config::{resolve_ffmpeg_path, AppSettings};

use chat_transformer_core::chat::{LayoutOptions, RenderOptions};

use chat_transformer_core::error::Error;

use chat_transformer_core::job::{

    run_pipeline_with_progress, JobOptions, JobPhase, PipelineConfig, PipelineProgress,

};

use chat_transformer_core::normalize_oauth_token;

use chat_transformer_core::url::parse_vod_id;

use chat_transformer_core::video::probe_playback_oauth;

use tauri::{AppHandle, Emitter, Manager};

use tokio_util::sync::CancellationToken;



use crate::commands::{JobDoneEvent, JobFailedEvent, ProgressEvent, StartJobRequest};

use crate::state::AppState;



pub fn phase_to_string(phase: JobPhase) -> String {

    match phase {

        JobPhase::Preflight => "preflight".into(),

        JobPhase::FetchParallel => "fetch_parallel".into(),

        JobPhase::Plan => "plan".into(),

        JobPhase::RenderOverlay => "render_overlay".into(),

        JobPhase::Composite => "composite".into(),

    }

}



pub fn spawn_job(

    app: AppHandle,

    state: &AppState,

    job_id: String,

    request: StartJobRequest,

) -> Result<(), String> {

    let vod_id = parse_vod_id(&request.vod_input).map_err(|e| e.to_string())?;

    let settings = state.get_settings();

    let cancel = CancellationToken::new();



    state.jobs.lock().unwrap().insert(

        job_id.clone(),

        crate::state::JobHandle {

            cancel: cancel.clone(),

        },

    );



    let client = state.client.clone();

    let work_dir = resolve_work_dir(&settings, &job_id);

    let output_path = PathBuf::from(&request.output_path);



    let job_options = JobOptions {

        trim_beginning: request.trim_beginning,

        trim_ending: request.trim_ending,

        work_dir: work_dir.clone(),

        output_path: output_path.clone(),

        keep_temp_files: true,

    };



    let resource_ffmpeg = app

        .path()

        .resource_dir()

        .ok()

        .map(|dir| dir.join("ffmpeg/ffmpeg.exe"));

    let config = build_pipeline_config(
        vod_id,
        request.vod_length_seconds,
        &settings,
        resource_ffmpeg.as_deref(),
    );



    let app_progress = app.clone();

    let job_id_progress = job_id.clone();

    let progress_cb: chat_transformer_core::job::ProgressCallback = Arc::new(move |p: PipelineProgress| {

        let event = ProgressEvent {

            job_id: job_id_progress.clone(),

            phase: phase_to_string(p.phase),

            overall_percent: p.overall_percent(),

            video_percent: p.video_percent,

            chat_percent: p.chat_percent,

            render_percent: p.render_percent,

            composite_percent: p.composite_percent,

            status_message: p.status_message,

        };

        let _ = app_progress.emit("job-progress", event);

    });



    let app_done = app.clone();

    let job_id_done = job_id.clone();

    let jobs = Arc::clone(&state.jobs);

    tokio::spawn(async move {

        let state = app_done.state::<AppState>();

        let mut config = config;



        if let Some(oauth) = config.oauth.clone() {

            match probe_playback_oauth(&client, &config.gql_base_url, config.vod_id, &oauth).await {

                Ok(()) => {}

                Err(Error::InvalidOAuth { .. }) => {

                    match state.wait_oauth_prompt(&app_done, &job_id_done).await {

                        Ok(true) => config.oauth = None,

                        Ok(false) => {

                            let _ = app_done.emit(

                                "job-cancelled",

                                JobFailedEvent {

                                    job_id: job_id_done.clone(),

                                    error: "無効なOAuthトークンのためキャンセルしました".into(),

                                },

                            );

                            jobs.lock().unwrap().remove(&job_id_done);

                            return;

                        }

                        Err(message) => {

                            let _ = app_done.emit(

                                "job-failed",

                                JobFailedEvent {

                                    job_id: job_id_done.clone(),

                                    error: message,

                                },

                            );

                            jobs.lock().unwrap().remove(&job_id_done);

                            return;

                        }

                    }

                }

                Err(e) => {

                    let _ = app_done.emit(

                        "job-failed",

                        JobFailedEvent {

                            job_id: job_id_done.clone(),

                            error: e.to_string(),

                        },

                    );

                    jobs.lock().unwrap().remove(&job_id_done);

                    return;

                }

            }

        }



        let result = run_pipeline_with_progress(

            &client,

            job_options,

            config,

            cancel,

            Some(progress_cb),

        )

        .await;



        match result {

            Ok(done) => {

                let _ = app_done.emit(

                    "job-done",

                    JobDoneEvent {

                        job_id: job_id_done.clone(),

                        output_path: done.output_path.to_string_lossy().into_owned(),

                    },

                );

            }

            Err(err) => {

                let message = err.to_string();

                let is_cancelled = message.contains("cancelled");

                let _ = app_done.emit(

                    if is_cancelled { "job-cancelled" } else { "job-failed" },

                    JobFailedEvent {

                        job_id: job_id_done.clone(),

                        error: message,

                    },

                );

            }

        }

        jobs.lock().unwrap().remove(&job_id_done);

    });



    Ok(())

}



pub fn cancel_job(state: &AppState, job_id: &str) -> Result<(), String> {

    let jobs = state.jobs.lock().unwrap();

    if let Some(handle) = jobs.get(job_id) {

        handle.cancel.cancel();

        Ok(())

    } else {

        Err(format!("job not found: {job_id}"))

    }

}



fn resolve_work_dir(settings: &AppSettings, job_id: &str) -> PathBuf {

    settings

        .work_directory

        .clone()

        .unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ChatFlowX"))

        .join("work")

        .join(job_id)

}



fn build_pipeline_config(

    vod_id: u64,

    vod_length_seconds: Option<f64>,

    settings: &AppSettings,

    resource_ffmpeg: Option<&std::path::Path>,

) -> PipelineConfig {

    let font_family = settings
        .font_family
        .clone()
        .unwrap_or_else(|| chat_transformer_core::config::DEFAULT_FONT_FAMILY.into());
    let font_size_px = settings.font_size_px as f64;
    let font_color = settings.font_color.clone();

    let layout = LayoutOptions {
        font_size_px,
        lane_height_px: font_size_px + 16.0,
        comment_color: font_color.clone(),
        scroll_speed_px_sec: chat_transformer_core::config::scroll_speed_px_sec_from_traverse(
            settings.scroll_traverse_seconds,
            chat_transformer_core::config::DEFAULT_VIDEO_WIDTH_PX,
        ),
        ng_words: chat_transformer_core::chat::parse_ng_words(&settings.ng_words),
        ..LayoutOptions::default()
    };

    let render = RenderOptions {
        font_family,
        font_size_px: font_size_px as f32,
        content_opacity: settings.comment_opacity as f32,
        ..RenderOptions::default()
    };

    PipelineConfig {

        vod_id,

        vod_length_seconds,

        gql_base_url: "https://gql.twitch.tv/gql".into(),

        playlist_base_url: "https://usher.ttvnw.net".into(),

        video_quality: "best".into(),

        layout,

        render,

        ffmpeg_path: resolve_ffmpeg_path(

            settings.ffmpeg_path.as_deref(),

            resource_ffmpeg,

        ),

        oauth: normalize_oauth_token(settings.oauth_token.clone()),

    }

}


