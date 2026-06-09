use std::time::{Duration, Instant};

use crate::job::state::JobPhase;

#[derive(Debug, Clone, Copy, Default)]
pub struct ProgressSnapshot {
    pub video_percent: f64,
    pub chat_percent: f64,
    pub render_percent: f64,
    pub composite_percent: f64,
    pub phase: JobPhase,
}

pub fn overall_percent(snapshot: &ProgressSnapshot) -> f64 {
    match snapshot.phase {
        JobPhase::Preflight => 0.0,
        JobPhase::FetchParallel => {
            snapshot.video_percent * 0.4 + snapshot.chat_percent * 0.25
        }
        JobPhase::Plan => 65.0,
        JobPhase::RenderOverlay => 65.0 + snapshot.render_percent * 0.2,
        JobPhase::Composite => 85.0 + snapshot.composite_percent * 0.15,
    }
}

#[derive(Debug)]
pub struct ProgressThrottle {
    min_interval: Duration,
    last_emit: Option<Instant>,
    emit_count: u32,
    window_start: Instant,
}

impl ProgressThrottle {
    pub fn new(max_per_second: u32) -> Self {
        let now = Instant::now();
        Self {
            min_interval: Duration::from_millis(1000 / max_per_second.max(1) as u64),
            last_emit: None,
            emit_count: 0,
            window_start: now,
        }
    }

    pub fn should_emit(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window_start) >= Duration::from_secs(1) {
            self.window_start = now;
            self.emit_count = 0;
        }

        if self.emit_count >= 10 {
            return false;
        }

        if let Some(last) = self.last_emit {
            if now.duration_since(last) < self.min_interval {
                return false;
            }
        }

        self.last_emit = Some(now);
        self.emit_count += 1;
        true
    }
}

pub fn throttle_progress<I>(
    updates: I,
    max_per_second: u32,
) -> usize
where
    I: IntoIterator<Item = Instant>,
{
    let mut throttle = ProgressThrottle::new(max_per_second);
    let mut emitted = 0usize;
    for t in updates {
        if throttle.should_emit(t) {
            emitted += 1;
        }
    }
    emitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn prg_001_fetch_parallel_partial() {
        let snap = ProgressSnapshot {
            video_percent: 50.0,
            chat_percent: 100.0,
            phase: JobPhase::FetchParallel,
            ..Default::default()
        };
        assert!((overall_percent(&snap) - 45.0).abs() < f64::EPSILON);
    }

    #[test]
    fn prg_002_fetch_parallel_complete() {
        let snap = ProgressSnapshot {
            video_percent: 100.0,
            chat_percent: 100.0,
            phase: JobPhase::FetchParallel,
            ..Default::default()
        };
        assert!((overall_percent(&snap) - 65.0).abs() < f64::EPSILON);
    }

    #[test]
    fn prg_003_render_half() {
        let snap = ProgressSnapshot {
            render_percent: 50.0,
            phase: JobPhase::RenderOverlay,
            ..Default::default()
        };
        assert!((overall_percent(&snap) - 75.0).abs() < f64::EPSILON);
    }

    #[test]
    fn prg_005_composite_half() {
        let snap = ProgressSnapshot {
            composite_percent: 50.0,
            phase: JobPhase::Composite,
            ..Default::default()
        };
        assert!((overall_percent(&snap) - 92.5).abs() < f64::EPSILON);
    }

    #[test]
    fn prg_004_throttle() {
        let start = Instant::now();
        let updates: Vec<Instant> = (0..100)
            .map(|i| start + Duration::from_millis(i * 10))
            .collect();
        let emitted = throttle_progress(updates, 10);
        assert!(emitted <= 10);
    }
}
