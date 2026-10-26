//! Port of `J/session/service/GameLoopWatchdog.java`: detects game loops that stopped ticking and
//! reaps their sessions.
//!
//! Every in-loop safeguard (the match timer, the crash handler) runs on the loop thread itself, so
//! a deadlocked or runaway frame disables all of them at once while the session keeps reporting
//! itself as alive. This is the one check that runs on another thread: it watches the loop's last
//! frame end time, the only signal that stops moving when the loop does, and hands stalled
//! sessions to [`SessionService::reap_stuck_session`].
//!
//! The same pass reads each surviving loop's frame rate and hands it to the frame rate alerter. A
//! loop that is merely too slow to play is invisible to the reaping threshold - it keeps
//! completing frames - and nothing else on the server looks at every session on a timer.
//!
//! Java records the stalled thread's stack trace. A Rust thread cannot read another thread's
//! stack, so the log and the record name the loop thread instead.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_sim::game::service::game_loop::GameLoopHandle;
use tracing::error;

use super::session_service::SessionService;
use crate::alert::frame_rate_alerter::{FrameRateAlerter, SessionFrameRate};

/// Where the sweep's frame rates go; the alerter in production.
pub trait FrameRateReporter: Send + Sync {
    fn report(&self, frame_rates: &[SessionFrameRate]);
}

impl FrameRateReporter for FrameRateAlerter {
    fn report(&self, frame_rates: &[SessionFrameRate]) {
        FrameRateAlerter::report(self, frame_rates);
    }
}

pub struct GameLoopWatchdog {
    session_service: Arc<SessionService>,
    stuck_threshold: Duration,
    frame_rate_reporter: Arc<dyn FrameRateReporter>,
}

fn current_time_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

impl GameLoopWatchdog {
    pub fn new(
        session_service: Arc<SessionService>,
        stuck_threshold: Duration,
        frame_rate_reporter: Arc<dyn FrameRateReporter>,
    ) -> Self {
        Self {
            session_service,
            stuck_threshold,
            frame_rate_reporter,
        }
    }

    /// One sweep; scheduled every `watchdog.check-interval-ms`.
    pub fn reap_stuck_sessions(&self) {
        let threshold_millis = self.stuck_threshold.as_millis() as i64;
        let mut frame_rates = Vec::new();
        let mut rates = Vec::new();
        let mut stalled = 0;

        for entry in self.session_service.get_session_entries() {
            let handle = &entry.handle;
            if !handle.is_running() {
                continue;
            }
            let stall_millis = current_time_millis() - handle.get_last_frame_end_millis();
            if let Some(fps) = frame_rate(handle, stall_millis) {
                rates.push(fps);
            }
            if stall_millis >= 10_000 {
                stalled += 1;
            }
            if stall_millis < threshold_millis {
                if let Some(fps) = frame_rate(handle, stall_millis) {
                    frame_rates.push(SessionFrameRate::new(
                        entry.session_object.get_session_id(),
                        fps,
                        entry.tick_rate,
                    ));
                }
                continue;
            }

            let thread_name = handle.loop_thread_name();
            let frame_num = handle.get_frame_num();
            error!(
                "[Watchdog] Loop stalled for {} ms; sessionId: {}, frame: {}, loop thread: {}",
                stall_millis,
                entry.session_object.get_session_id(),
                frame_num,
                thread_name.as_deref().unwrap_or("(thread gone)")
            );

            let mut end_detail = format!("stalled for {stall_millis} ms at frame {frame_num}");
            if let Some(thread_name) = thread_name {
                end_detail.push_str("\nloop thread: ");
                end_detail.push_str(&thread_name);
            }
            self.session_service
                .reap_stuck_session(&entry.session_object, &end_detail);
            metrics::counter!("wordonline_loop_reaped_total").increment(1);
        }

        rates.sort_by(f64::total_cmp);
        metrics::gauge!("wordonline_loop_sessions").set(rates.len() as f64);
        metrics::gauge!("wordonline_loop_stalled").set(stalled as f64);
        let (mean, p10, min) = if rates.is_empty() {
            (0., 0., 0.)
        } else {
            (
                rates.iter().sum::<f64>() / rates.len() as f64,
                rates[(rates.len() - 1) / 10],
                rates[0],
            )
        };
        metrics::gauge!("wordonline_loop_fps_mean").set(mean);
        metrics::gauge!("wordonline_loop_fps_p10").set(p10);
        metrics::gauge!("wordonline_loop_fps_min").set(min);
        self.frame_rate_reporter.report(&frame_rates);
    }
}

/// The rate of the last completed frame, or of the frame currently in flight once that one has
/// run longer. Without the second half a loop that is falling behind keeps reporting the
/// comfortable rate of the frame before it started struggling.
fn frame_rate(handle: &GameLoopHandle, stall_millis: i64) -> Option<f64> {
    let frame_seconds = f64::from(handle.get_delta_time()).max(stall_millis as f64 / 1000.0);
    (frame_seconds > 0.0).then(|| 1.0 / frame_seconds)
}
