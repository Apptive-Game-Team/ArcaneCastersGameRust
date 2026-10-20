//! Port of `J/local/FrameRateRecorder.java`.

use std::time::Instant;

/// Anything past this many intervals is dropped rather than grown without bound.
pub const MAX_INTERVALS: usize = 1 << 20;
const NANOS_PER_SECOND: f64 = 1_000_000_000.0;
const INITIAL_CAPACITY: usize = 4096;

/// Keeps every frame-start-to-frame-start interval of one match so the match can report its mean
/// and its 10th percentile frame rate. The shared servers only keep min, max and mean per match,
/// which cannot give a percentile.
///
/// Written by the loop thread once per frame and read once when the match ends; the watchdog may
/// read it from another thread after reaping a stalled loop, so the owner keeps it behind a lock.
/// A fifteen minute match at 240 FPS is about 216,000 intervals, 1.7 MB.
#[derive(Debug)]
pub struct FrameRateRecorder {
    intervals: Vec<u64>,
    previous_frame_start: Option<Instant>,
    total_nanos: u64,
}

impl Default for FrameRateRecorder {
    fn default() -> Self {
        Self {
            intervals: Vec::with_capacity(INITIAL_CAPACITY),
            previous_frame_start: None,
            total_nanos: 0,
        }
    }
}

impl FrameRateRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_frame_start(&mut self, now: Instant) {
        let previous = self.previous_frame_start.replace(now);
        let Some(previous) = previous else {
            return;
        };
        if self.intervals.len() >= MAX_INTERVALS {
            return;
        }
        let interval = (now.saturating_duration_since(previous).as_nanos() as u64).max(1);
        self.intervals.push(interval);
        self.total_nanos += interval;
    }

    /// Frames per second over the whole match; 0 when fewer than two frames ran.
    pub fn mean_fps(&self) -> f64 {
        if self.intervals.is_empty() {
            return 0.0;
        }
        self.intervals.len() as f64 * NANOS_PER_SECOND / self.total_nanos as f64
    }

    /// The frame rate that 90% of frames met or beat: the reciprocal of the 90th percentile
    /// interval (nearest rank). 0 when fewer than two frames ran.
    pub fn p10_fps(&self) -> f64 {
        let size = self.intervals.len();
        if size == 0 {
            return 0.0;
        }
        let mut sorted = self.intervals.clone();
        sorted.sort_unstable();
        let rank = (0.9 * size as f64).ceil() as i64 - 1;
        let interval = sorted[rank.clamp(0, size as i64 - 1) as usize];
        NANOS_PER_SECOND / interval as f64
    }
}

#[cfg(test)]
mod tests {
    //! `FrameRateRecorderTest`.

    use std::time::Duration;

    use super::*;

    const MILLISECOND: Duration = Duration::from_millis(1);

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 0.01
    }

    #[test]
    fn reports_zero_before_two_frames() {
        let mut recorder = FrameRateRecorder::new();
        recorder.record_frame_start(Instant::now());

        assert_eq!(recorder.mean_fps(), 0.0);
        assert_eq!(recorder.p10_fps(), 0.0);
    }

    #[test]
    fn p10_is_the_rate_ninety_percent_of_frames_met() {
        let mut recorder = FrameRateRecorder::new();
        let mut now = Instant::now();
        recorder.record_frame_start(now);
        // 90 frames of 10 ms and 10 slow frames of 50 ms.
        for _ in 0..90 {
            now += 10 * MILLISECOND;
            recorder.record_frame_start(now);
        }
        for _ in 0..10 {
            now += 50 * MILLISECOND;
            recorder.record_frame_start(now);
        }

        assert!(
            close(recorder.mean_fps(), 100.0 / 1.4),
            "{}",
            recorder.mean_fps()
        );
        assert!(close(recorder.p10_fps(), 100.0), "{}", recorder.p10_fps());
    }

    #[test]
    fn one_slow_frame_in_ten_drags_p10_down() {
        let mut recorder = FrameRateRecorder::new();
        let mut now = Instant::now();
        recorder.record_frame_start(now);
        for _ in 0..88 {
            now += 10 * MILLISECOND;
            recorder.record_frame_start(now);
        }
        for _ in 0..12 {
            now += 20 * MILLISECOND;
            recorder.record_frame_start(now);
        }

        assert!(close(recorder.p10_fps(), 50.0), "{}", recorder.p10_fps());
    }
}
