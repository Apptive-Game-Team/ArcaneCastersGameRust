//! Load-test instrumentation: the frame rate the running loops actually achieve. Port of the
//! game capacity test's `LoopFpsMetrics.java`.
//!
//! Each loop's rate is the number of frames it completed since the previous sample divided by the
//! time since that sample. `delta_time` is not used: after a frame overruns its deadline the loop
//! runs the next frame without sleeping, so that frame's `delta_time` is only its update time and
//! `1 / delta_time` reads hundreds of frames per second on an overloaded server. A loop that
//! completed no frame over the interval reads zero. A session seen for the first time has no
//! baseline and is left out of the rates until the next sample.
//!
//! The tenth percentile is the number capacity work needs: a mean stays comfortable long after
//! the slowest sessions have become unplayable.
//!
//! Published as `wordonline_loop_fps_{mean,p10,min}`, `wordonline_loop_sessions` and
//! `wordonline_loop_stalled`, rounded to hundredths of a frame per second as Java's centi-fps
//! gauges are.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::session_service::SessionService;

const STALL_THRESHOLD_MS: i64 = 10_000;

/// One sample over every running loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopFpsSample {
    pub mean: f64,
    pub p10: f64,
    pub min: f64,
    /// Running loops, including those without a baseline yet.
    pub sessions: usize,
    pub stalled: usize,
}

/// A running loop as the sample sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopFrame {
    /// How long ago its last frame ended, in milliseconds.
    pub frame_age_ms: i64,
    /// Frames completed since the previous sample, and the seconds since that sample; `None`
    /// for a loop the previous sample did not see.
    pub progress: Option<FrameProgress>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameProgress {
    pub frames: i64,
    pub seconds: f64,
}

impl LoopFpsSample {
    pub fn compute(frames: &[LoopFrame]) -> LoopFpsSample {
        let mut rates = Vec::with_capacity(frames.len());
        let mut total = 0.0;
        let mut stalled = 0;
        for frame in frames {
            if frame.frame_age_ms.max(0) >= STALL_THRESHOLD_MS {
                stalled += 1;
            }
            let Some(progress) = frame.progress else {
                continue;
            };
            let fps = if progress.seconds > 0.0 {
                progress.frames.max(0) as f64 / progress.seconds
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
                sessions: frames.len(),
                stalled,
            };
        }

        rates.sort_by(f64::total_cmp);
        let p10_index = (0.1 * (rates.len() - 1) as f64).floor() as usize;
        LoopFpsSample {
            mean: centis(total / rates.len() as f64),
            p10: centis(rates[p10_index]),
            min: centis(rates[0]),
            sessions: frames.len(),
            stalled,
        }
    }
}

/// Java keeps the gauges as `Math.round(fps * 100)` and publishes them divided by 100.
fn centis(fps: f64) -> f64 {
    (fps * 100.0 + 0.5).floor() / 100.0
}

#[derive(Debug, Clone, Copy)]
struct Baseline {
    frame_num: i32,
    sampled_at: Instant,
}

pub struct LoopFpsMetrics {
    session_service: Arc<SessionService>,
    /// The previous sample's frame number per session id.
    baselines: Mutex<HashMap<String, Baseline>>,
}

impl LoopFpsMetrics {
    pub fn new(session_service: Arc<SessionService>) -> LoopFpsMetrics {
        LoopFpsMetrics {
            session_service,
            baselines: Mutex::new(HashMap::new()),
        }
    }

    /// One sample; scheduled every `loop.fps.sample-interval-ms`.
    pub fn sample(&self) {
        let mut baselines = self
            .baselines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now_millis = current_time_millis();
        let now = Instant::now();
        let mut next_baselines = HashMap::with_capacity(baselines.len());
        let mut frames = Vec::new();
        for entry in self.session_service.get_session_entries() {
            if !entry.handle.is_running() {
                continue;
            }
            let session_id = entry.session_object.get_session_id().to_string();
            let frame_num = entry.handle.get_frame_num();
            let progress = baselines.get(&session_id).map(|previous| FrameProgress {
                frames: i64::from(frame_num) - i64::from(previous.frame_num),
                seconds: (now - previous.sampled_at).as_secs_f64(),
            });
            frames.push(LoopFrame {
                frame_age_ms: now_millis - entry.handle.get_last_frame_end_millis(),
                progress,
            });
            next_baselines.insert(
                session_id,
                Baseline {
                    frame_num,
                    sampled_at: now,
                },
            );
        }
        *baselines = next_baselines;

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

    fn progressed(frames: i64, seconds: f64) -> LoopFrame {
        LoopFrame {
            frame_age_ms: 0,
            progress: Some(FrameProgress { frames, seconds }),
        }
    }

    fn at_fps(fps: i64) -> LoopFrame {
        progressed(fps * 2, 2.0)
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
        let frames: Vec<LoopFrame> = (1..=20).rev().map(at_fps).collect();
        let sample = LoopFpsSample::compute(&frames);
        assert_eq!(sample.p10, 2.0);
        assert_eq!(sample.min, 1.0);
        assert_eq!(sample.mean, 10.5);
        assert_eq!(sample.sessions, 20);
    }

    #[test]
    fn p10_of_up_to_ten_loops_is_the_slowest() {
        let frames: Vec<LoopFrame> = (1..=10).map(at_fps).collect();
        assert_eq!(LoopFpsSample::compute(&frames).p10, 1.0);
        let frames: Vec<LoopFrame> = (1..=11).map(at_fps).collect();
        assert_eq!(LoopFpsSample::compute(&frames).p10, 2.0);
    }

    #[test]
    fn the_rate_is_frames_over_the_interval() {
        // 37 frames in 2.05 s is 18.0487... fps.
        assert_eq!(LoopFpsSample::compute(&[progressed(37, 2.05)]).mean, 18.05);
        // A loop that completed nothing over the interval reads zero.
        assert_eq!(LoopFpsSample::compute(&[progressed(0, 2.0)]).min, 0.0);
    }

    #[test]
    fn a_loop_without_a_baseline_counts_as_running_but_has_no_rate() {
        let first_seen = LoopFrame {
            frame_age_ms: 0,
            progress: None,
        };
        let sample = LoopFpsSample::compute(&[first_seen, at_fps(20)]);
        assert_eq!(sample.sessions, 2);
        assert_eq!(sample.mean, 20.0);
        let sample = LoopFpsSample::compute(&[first_seen]);
        assert_eq!((sample.sessions, sample.mean), (1, 0.0));
    }

    #[test]
    fn a_loop_ten_seconds_past_its_last_frame_counts_as_stalled() {
        let stalled = LoopFrame {
            frame_age_ms: 10_000,
            progress: Some(FrameProgress {
                frames: 0,
                seconds: 2.0,
            }),
        };
        let slow = LoopFrame {
            frame_age_ms: 9_999,
            progress: None,
        };
        let sample = LoopFpsSample::compute(&[stalled, slow]);
        assert_eq!(sample.stalled, 1);
        assert_eq!(sample.min, 0.0);
        assert_eq!(sample.sessions, 2);
    }
}
