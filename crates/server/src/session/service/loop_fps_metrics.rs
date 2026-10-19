//! Load-test instrumentation: the frame rate the running loops actually achieve. Port of the
//! game capacity test's `LoopFpsMetrics.java`.
//!
//! `delta_time` alone cannot answer that. It holds the last *completed* frame, so a loop that has
//! been off the CPU for eight seconds still reports the 20 fps of the frame before it stalled, and
//! an average over such loops reads as healthy while the sessions are starving. Each loop's frame
//! rate is therefore taken over whichever is longer, its last frame or the time since that frame
//! ended, which decays a starved loop towards zero as it starves.
//!
//! The tenth percentile is the number capacity work needs: a mean stays comfortable long after
//! the slowest sessions have become unplayable.
//!
//! Published as `wordonline_loop_fps_{mean,p10,min}`, `wordonline_loop_sessions` and
//! `wordonline_loop_stalled`, rounded to hundredths of a frame per second as Java's centi-fps
//! gauges are.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::session_service::SessionService;

const STALL_THRESHOLD_MS: i64 = 10_000;

/// One sample over every running loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopFpsSample {
    pub mean: f64,
    pub p10: f64,
    pub min: f64,
    pub sessions: usize,
    pub stalled: usize,
}

/// A running loop as the sample sees it: the length of its last completed frame in seconds, and
/// how long ago that frame ended in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopFrame {
    pub delta_time: f64,
    pub frame_age_ms: i64,
}

impl LoopFpsSample {
    pub fn compute(frames: &[LoopFrame]) -> LoopFpsSample {
        let mut rates = Vec::with_capacity(frames.len());
        let mut total = 0.0;
        let mut stalled = 0;
        for frame in frames {
            let frame_age_ms = frame.frame_age_ms.max(0);
            if frame_age_ms >= STALL_THRESHOLD_MS {
                stalled += 1;
            }
            let frame_seconds = frame.delta_time.max(frame_age_ms as f64 / 1000.0);
            let fps = if frame_seconds > 0.0 {
                1.0 / frame_seconds
            } else {
                0.0
            };
            rates.push(fps);
            total += fps;
        }

        if rates.is_empty() {
            return LoopFpsSample {
                mean: 0.0,
                p10: 0.0,
                min: 0.0,
                sessions: 0,
                stalled,
            };
        }

        rates.sort_by(f64::total_cmp);
        let p10_index = (0.1 * (rates.len() - 1) as f64).floor() as usize;
        LoopFpsSample {
            mean: centis(total / rates.len() as f64),
            p10: centis(rates[p10_index]),
            min: centis(rates[0]),
            sessions: rates.len(),
            stalled,
        }
    }
}

/// Java keeps the gauges as `Math.round(fps * 100)` and publishes them divided by 100.
fn centis(fps: f64) -> f64 {
    (fps * 100.0 + 0.5).floor() / 100.0
}

pub struct LoopFpsMetrics {
    session_service: Arc<SessionService>,
}

impl LoopFpsMetrics {
    pub fn new(session_service: Arc<SessionService>) -> LoopFpsMetrics {
        LoopFpsMetrics { session_service }
    }

    /// One sample; scheduled every `loop.fps.sample-interval-ms`.
    pub fn sample(&self) {
        let now = current_time_millis();
        let frames: Vec<LoopFrame> = self
            .session_service
            .get_session_entries()
            .iter()
            .filter(|entry| entry.handle.is_running())
            .map(|entry| LoopFrame {
                delta_time: f64::from(entry.handle.get_delta_time()),
                frame_age_ms: now - entry.handle.get_last_frame_end_millis(),
            })
            .collect();
        let sample = LoopFpsSample::compute(&frames);
        metrics::gauge!("wordonline_loop_fps_mean").set(sample.mean);
        metrics::gauge!("wordonline_loop_fps_p10").set(sample.p10);
        metrics::gauge!("wordonline_loop_fps_min").set(sample.min);
        metrics::gauge!("wordonline_loop_sessions").set(sample.sessions as f64);
        metrics::gauge!("wordonline_loop_stalled").set(sample.stalled as f64);
    }
}

fn current_time_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(delta_time: f64, frame_age_ms: i64) -> LoopFrame {
        LoopFrame {
            delta_time,
            frame_age_ms,
        }
    }

    #[test]
    fn no_running_loop_reads_zero() {
        assert_eq!(
            LoopFpsSample::compute(&[]),
            LoopFpsSample {
                mean: 0.0,
                p10: 0.0,
                min: 0.0,
                sessions: 0,
                stalled: 0,
            }
        );
    }

    #[test]
    fn p10_is_the_floor_index_of_the_sorted_rates() {
        // Rates 1..=20 fps, given out of order. n = 20, so the index is floor(0.1 * 19) = 1:
        // the second slowest, 2 fps.
        let frames: Vec<LoopFrame> = (1..=20)
            .rev()
            .map(|fps| running(1.0 / f64::from(fps), 0))
            .collect();
        let sample = LoopFpsSample::compute(&frames);
        assert_eq!(sample.p10, 2.0);
        assert_eq!(sample.min, 1.0);
        assert_eq!(sample.mean, 10.5);
        assert_eq!(sample.sessions, 20);
    }

    #[test]
    fn p10_of_up_to_ten_loops_is_the_slowest() {
        let frames: Vec<LoopFrame> = (1..=10)
            .map(|fps| running(1.0 / f64::from(fps), 0))
            .collect();
        assert_eq!(LoopFpsSample::compute(&frames).p10, 1.0);
        let frames: Vec<LoopFrame> = (1..=11)
            .map(|fps| running(1.0 / f64::from(fps), 0))
            .collect();
        assert_eq!(LoopFpsSample::compute(&frames).p10, 2.0);
    }

    #[test]
    fn a_frame_in_flight_longer_than_the_last_one_sets_the_rate() {
        // The last frame took 50 ms (20 fps), but it ended 400 ms ago: 2.5 fps.
        let sample = LoopFpsSample::compute(&[running(0.05, 400)]);
        assert_eq!(sample.mean, 2.5);
        assert_eq!(sample.stalled, 0);
    }

    #[test]
    fn a_loop_ten_seconds_past_its_last_frame_counts_as_stalled() {
        let sample = LoopFpsSample::compute(&[running(0.05, 10_000), running(0.05, 9_999)]);
        assert_eq!(sample.stalled, 1);
        assert_eq!(sample.min, 0.1);
        assert_eq!(sample.sessions, 2);
    }

    #[test]
    fn rates_round_to_hundredths() {
        // 1 / 0.03 = 33.333... fps
        assert_eq!(LoopFpsSample::compute(&[running(0.03, 0)]).mean, 33.33);
        // Before the first frame both are zero, which Java reads as 0 fps.
        assert_eq!(LoopFpsSample::compute(&[running(0.0, 0)]).mean, 0.0);
    }
}
