#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JobPhase {
    #[default]
    Preflight,
    FetchParallel,
    Plan,
    RenderOverlay,
    Composite,
}

#[derive(Debug, Clone)]
pub struct JobState {
    pub status: JobStatus,
    pub phase: JobPhase,
    pub video_done: bool,
    pub chat_done: bool,
}

impl JobState {
    pub fn new() -> Self {
        Self {
            status: JobStatus::Running,
            phase: JobPhase::Preflight,
            video_done: false,
            chat_done: false,
        }
    }

    pub fn transition_preflight_done(&mut self) {
        self.phase = JobPhase::FetchParallel;
    }

    pub fn on_video_done(&mut self) {
        self.video_done = true;
    }

    pub fn on_chat_done(&mut self) {
        self.chat_done = true;
    }

    pub fn on_both_done(&mut self) {
        if self.video_done && self.chat_done {
            self.phase = JobPhase::Plan;
        }
    }

    pub fn on_plan_done(&mut self) {
        self.phase = JobPhase::RenderOverlay;
    }

    pub fn on_render_done(&mut self) {
        self.phase = JobPhase::Composite;
    }

    pub fn on_composite_done(&mut self) {
        self.status = JobStatus::Done;
    }

    pub fn cancel(&mut self) {
        self.status = JobStatus::Cancelled;
    }

    pub fn on_video_error(&mut self) {
        self.status = JobStatus::Failed;
    }
}

impl Default for JobState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_001_preflight_to_fetch_parallel() {
        let mut state = JobState::new();
        state.transition_preflight_done();
        assert_eq!(state.phase, JobPhase::FetchParallel);
    }

    #[test]
    fn job_002_video_only_done_stays_fetch_parallel() {
        let mut state = JobState::new();
        state.transition_preflight_done();
        state.on_video_done();
        assert_eq!(state.phase, JobPhase::FetchParallel);
    }

    #[test]
    fn job_003_both_done_moves_to_plan() {
        let mut state = JobState::new();
        state.transition_preflight_done();
        state.on_video_done();
        state.on_chat_done();
        state.on_both_done();
        assert_eq!(state.phase, JobPhase::Plan);
    }

    #[test]
    fn job_004_plan_done_to_render() {
        let mut state = JobState::new();
        state.phase = JobPhase::Plan;
        state.on_plan_done();
        assert_eq!(state.phase, JobPhase::RenderOverlay);
    }

    #[test]
    fn job_005_render_done_to_composite() {
        let mut state = JobState::new();
        state.phase = JobPhase::RenderOverlay;
        state.on_render_done();
        assert_eq!(state.phase, JobPhase::Composite);
    }

    #[test]
    fn job_006_composite_done() {
        let mut state = JobState::new();
        state.on_composite_done();
        assert_eq!(state.status, JobStatus::Done);
    }

    #[test]
    fn job_007_cancel_during_fetch() {
        let mut state = JobState::new();
        state.transition_preflight_done();
        state.cancel();
        assert_eq!(state.status, JobStatus::Cancelled);
        assert_eq!(state.phase, JobPhase::FetchParallel);
    }

    #[test]
    fn job_008_video_error() {
        let mut state = JobState::new();
        state.transition_preflight_done();
        state.on_video_error();
        assert_eq!(state.status, JobStatus::Failed);
        assert_ne!(state.phase, JobPhase::Plan);
    }
}
