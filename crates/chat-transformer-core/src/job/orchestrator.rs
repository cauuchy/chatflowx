use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::Result;
use crate::job::state::{JobState, JobStatus};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct JobOptions {
    pub trim_beginning: Option<f64>,
    pub trim_ending: Option<f64>,
    pub work_dir: PathBuf,
    pub output_path: PathBuf,
    pub keep_temp_files: bool,
}

#[derive(Debug)]
pub struct RunResult {
    pub status: JobStatus,
    pub work_dir: PathBuf,
    pub output_path: PathBuf,
}

pub struct OrchestratorHooks {
    pub fetch_video:
        Box<dyn Fn(JobOptions) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> + Send + Sync>,
    pub fetch_chat:
        Box<dyn Fn(JobOptions) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> + Send + Sync>,
    pub plan: Box<dyn Fn(JobOptions) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> + Send + Sync>,
    pub render: Box<dyn Fn(JobOptions) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> + Send + Sync>,
    pub composite:
        Box<dyn Fn(JobOptions) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> + Send + Sync>,
}

pub struct JobOrchestrator {
    hooks: OrchestratorHooks,
    cancelled: Arc<AtomicBool>,
}

impl JobOrchestrator {
    pub fn new(hooks: OrchestratorHooks) -> Self {
        Self {
            hooks,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub async fn run(&self, options: JobOptions) -> Result<RunResult> {
        let mut state = JobState::new();
        state.transition_preflight_done();

        let (video_res, chat_res) = tokio::join!(
            (self.hooks.fetch_video)(options.clone()),
            (self.hooks.fetch_chat)(options.clone())
        );

        if self.cancelled.load(Ordering::SeqCst) {
            state.cancel();
            return Ok(RunResult {
                status: state.status,
                work_dir: options.work_dir,
                output_path: options.output_path,
            });
        }

        video_res?;
        chat_res?;
        state.on_video_done();
        state.on_chat_done();
        state.on_both_done();

        (self.hooks.plan)(options.clone()).await?;
        state.on_plan_done();

        (self.hooks.render)(options.clone()).await?;
        state.on_render_done();

        match (self.hooks.composite)(options.clone()).await {
            Ok(()) => {
                state.on_composite_done();
            }
            Err(e) => {
                if !options.keep_temp_files {
                    // NFR-05: keep work dir on composite failure
                }
                return Err(e);
            }
        }

        Ok(RunResult {
            status: state.status,
            work_dir: options.work_dir,
            output_path: options.output_path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[tokio::test]
    async fn job_009_orchestrator_order() {
        let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let log_v = log.clone();
        let log_c = log.clone();
        let log_p = log.clone();
        let log_r = log.clone();
        let log_cmp = log.clone();

        let delay = |name: &'static str, log: Arc<Mutex<Vec<&'static str>>>| {
            Box::pin(async move {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                log.lock().unwrap().push(name);
                Ok(())
            }) as Pin<Box<dyn Future<Output = Result<()>> + Send>>
        };

        let orch = JobOrchestrator::new(OrchestratorHooks {
            fetch_video: Box::new(move |_| delay("video", log_v.clone())),
            fetch_chat: Box::new(move |_| delay("chat", log_c.clone())),
            plan: Box::new(move |_| delay("plan", log_p.clone())),
            render: Box::new(move |_| delay("render", log_r.clone())),
            composite: Box::new(move |_| delay("composite", log_cmp.clone())),
        });

        let options = JobOptions {
            work_dir: PathBuf::from("work/test"),
            output_path: PathBuf::from("out.mp4"),
            ..Default::default()
        };

        let result = orch.run(options).await.unwrap();
        assert_eq!(result.status, JobStatus::Done);

        let steps = log.lock().unwrap();
        assert!(steps.contains(&"video"));
        assert!(steps.contains(&"chat"));
        let plan_idx = steps.iter().position(|s| *s == "plan").unwrap();
        let video_idx = steps.iter().position(|s| *s == "video").unwrap();
        let chat_idx = steps.iter().position(|s| *s == "chat").unwrap();
        assert!(plan_idx > video_idx);
        assert!(plan_idx > chat_idx);
        assert_eq!(steps.last(), Some(&"composite"));
    }

    #[tokio::test]
    async fn job_010_trim_passed_to_fetchers() {
        let trim_begin = Arc::new(Mutex::new(None::<f64>));
        let trim_end = Arc::new(Mutex::new(None::<f64>));
        let tb = trim_begin.clone();
        let te = trim_end.clone();

        let noop = |_: JobOptions| {
            Box::pin(async { Ok(()) }) as Pin<Box<dyn Future<Output = Result<()>> + Send>>
        };

        let orch = JobOrchestrator::new(OrchestratorHooks {
            fetch_video: Box::new(move |opts| {
                *tb.lock().unwrap() = opts.trim_beginning;
                *te.lock().unwrap() = opts.trim_ending;
                noop(opts)
            }),
            fetch_chat: Box::new(noop),
            plan: Box::new(noop),
            render: Box::new(noop),
            composite: Box::new(noop),
        });

        let options = JobOptions {
            trim_beginning: Some(60.0),
            trim_ending: Some(120.0),
            work_dir: PathBuf::from("work"),
            output_path: PathBuf::from("out.mp4"),
            ..Default::default()
        };

        orch.run(options).await.unwrap();
        assert_eq!(*trim_begin.lock().unwrap(), Some(60.0));
        assert_eq!(*trim_end.lock().unwrap(), Some(120.0));
    }

    #[tokio::test]
    async fn job_011_composite_failure_keeps_work_dir() {
        let dir = tempfile::tempdir().unwrap();
        let work_dir = dir.path().to_path_buf();

        let noop = |_: JobOptions| {
            Box::pin(async { Ok(()) }) as Pin<Box<dyn Future<Output = Result<()>> + Send>>
        };

        let orch = JobOrchestrator::new(OrchestratorHooks {
            fetch_video: Box::new(noop),
            fetch_chat: Box::new(noop),
            plan: Box::new(noop),
            render: Box::new(noop),
            composite: Box::new(|_| {
                Box::pin(async {
                    Err(crate::error::Error::Ffmpeg {
                        message: "mock composite failure".into(),
                    })
                }) as Pin<Box<dyn Future<Output = Result<()>> + Send>>
            }),
        });

        std::fs::write(work_dir.join("video.mp4"), b"video").unwrap();
        std::fs::write(work_dir.join("chat.mp4"), b"overlay").unwrap();

        let options = JobOptions {
            work_dir: work_dir.clone(),
            output_path: work_dir.join("out.mp4"),
            keep_temp_files: true,
            ..Default::default()
        };

        let result = orch.run(options).await;
        assert!(result.is_err());
        assert!(work_dir.join("video.mp4").exists());
        assert!(work_dir.join("chat.mp4").exists());
    }
}
