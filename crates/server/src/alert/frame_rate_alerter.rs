//! Raises a Discord alert while game loops are running below their target frame rate.
//!
//! The frame rates come from the watchdog sweep that already walks every session, so this type
//! holds no schedule of its own; it is called with whatever that sweep saw and decides what is
//! worth saying.
//!
//! What it says is one message per episode, not one per session per sweep. A server past its
//! capacity has dozens of slow sessions and the sweep repeats every few seconds, so the naive
//! form is a few hundred webhook posts a minute - past Discord's rate limit and useless to read.
//! An episode opens with a summary, repeats at most once per `cooldown` while it lasts, and
//! closes with a recovery line.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::alert::config::alert_properties::AlertProperties;
use crate::alert::discord_notifier::AlertSink;

const NAMED_SESSIONS: usize = 3;

/// One entry per running session.
///
/// `fps` is the frames per second of the last frame, or of the time spent inside the current
/// one when that is already longer - a loop that stopped ticking reads as slow rather than as
/// whatever it managed before it stopped. `target_fps` is the session's tick rate, which the
/// threshold is a share of.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionFrameRate {
    pub session_id: String,
    pub fps: f64,
    pub target_fps: i32,
}

impl SessionFrameRate {
    pub fn new(session_id: impl Into<String>, fps: f64, target_fps: i32) -> SessionFrameRate {
        SessionFrameRate {
            session_id: session_id.into(),
            fps,
            target_fps,
        }
    }
}

/// A source of "now"; a seam for tests.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
}

#[derive(Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

#[derive(Debug, Default)]
struct Episode {
    last_alert_at: Option<Instant>,
    degraded: bool,
}

pub struct FrameRateAlerter {
    fps_threshold_ratio: f64,
    cooldown: Duration,
    notifier: Arc<dyn AlertSink>,
    clock: Arc<dyn Clock>,
    episode: Mutex<Episode>,
}

impl FrameRateAlerter {
    pub fn new(properties: &AlertProperties, notifier: Arc<dyn AlertSink>) -> FrameRateAlerter {
        FrameRateAlerter::with_clock(properties, notifier, Arc::new(SystemClock))
    }

    pub fn with_clock(
        properties: &AlertProperties,
        notifier: Arc<dyn AlertSink>,
        clock: Arc<dyn Clock>,
    ) -> FrameRateAlerter {
        FrameRateAlerter {
            fps_threshold_ratio: properties.fps_threshold_ratio,
            cooldown: properties.cooldown,
            notifier,
            clock,
            episode: Mutex::new(Episode::default()),
        }
    }

    /// `frame_rates` holds one entry per running session, in whatever order the sweep found
    /// them.
    pub fn report(&self, frame_rates: &[SessionFrameRate]) {
        let mut episode = self.episode.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.notifier.is_enabled() {
            return;
        }

        let mut slow: Vec<&SessionFrameRate> = frame_rates
            .iter()
            .filter(|rate| rate.fps < self.fps_threshold_ratio * f64::from(rate.target_fps))
            .collect();
        slow.sort_by(|a, b| {
            let ratio = |rate: &SessionFrameRate| rate.fps / f64::from(rate.target_fps);
            ratio(a).total_cmp(&ratio(b))
        });

        if slow.is_empty() {
            if episode.degraded {
                episode.degraded = false;
                episode.last_alert_at = None;
                self.notifier.send(&format!(
                    "Game loops recovered: all {} session(s) are back above {:.0}% of their tick rate.",
                    frame_rates.len(),
                    self.fps_threshold_ratio * 100.0
                ));
            }
            return;
        }

        let now = self.clock.now();
        if episode.degraded
            && episode
                .last_alert_at
                .is_some_and(|last| now < last + self.cooldown)
        {
            return;
        }

        episode.degraded = true;
        episode.last_alert_at = Some(now);
        self.notifier
            .send(&self.summarize(&slow, frame_rates.len()));
    }

    fn summarize(&self, slow: &[&SessionFrameRate], total: usize) -> String {
        let worst = slow
            .iter()
            .take(NAMED_SESSIONS)
            .map(|rate| {
                format!(
                    "{} {:.1}/{} fps",
                    rate.session_id, rate.fps, rate.target_fps
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "Game loops below {:.0}% of their tick rate: {} of {} session(s). Slowest: {}{}",
            self.fps_threshold_ratio * 100.0,
            slow.len(),
            total,
            worst,
            if slow.len() > NAMED_SESSIONS {
                ", ..."
            } else {
                ""
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct RecordingSink {
        enabled: bool,
        sent: Mutex<Vec<String>>,
    }

    impl AlertSink for RecordingSink {
        fn is_enabled(&self) -> bool {
            self.enabled
        }

        fn send(&self, content: &str) {
            self.sent.lock().unwrap().push(content.to_string());
        }
    }

    struct ManualClock {
        start: Instant,
        offset: Mutex<Duration>,
    }

    impl ManualClock {
        fn advance_to(&self, offset: Duration) {
            *self.offset.lock().unwrap() = offset;
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> Instant {
            self.start + *self.offset.lock().unwrap()
        }
    }

    fn setup(enabled: bool) -> (FrameRateAlerter, Arc<RecordingSink>, Arc<ManualClock>) {
        let sink = Arc::new(RecordingSink {
            enabled,
            sent: Mutex::new(Vec::new()),
        });
        let clock = Arc::new(ManualClock {
            start: Instant::now(),
            offset: Mutex::new(Duration::ZERO),
        });
        let properties = AlertProperties::new(
            Some(true),
            Some("https://discord.example/webhook"),
            Some(0.75),
            Some(Duration::from_secs(5 * 60)),
        );
        let alerter = FrameRateAlerter::with_clock(&properties, sink.clone(), clock.clone());
        (alerter, sink, clock)
    }

    fn sent(sink: &RecordingSink) -> Vec<String> {
        sink.sent.lock().unwrap().clone()
    }

    #[test]
    fn alerts_when_a_session_falls_below_the_threshold() {
        let (alerter, sink, _) = setup(true);
        alerter.report(&[
            SessionFrameRate::new("session-1", 9.5, 20),
            SessionFrameRate::new("session-2", 20.0, 20),
        ]);
        let sent = sent(&sink);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("1 of 2 session(s)"));
        assert!(sent[0].contains("session-1 9.5/20 fps"));
    }

    #[test]
    fn stays_quiet_while_every_session_keeps_up() {
        let (alerter, sink, _) = setup(true);
        alerter.report(&[SessionFrameRate::new("session-1", 19.9, 20)]);
        assert!(sent(&sink).is_empty());
    }

    #[test]
    fn measures_each_session_against_its_own_tick_rate() {
        let (alerter, sink, _) = setup(true);
        alerter.report(&[
            SessionFrameRate::new("fast-but-slow", 44.0, 60),
            SessionFrameRate::new("slow-but-fine", 16.0, 20),
        ]);
        let sent = sent(&sink);
        assert!(sent[0].contains("1 of 2 session(s)"));
        assert!(sent[0].contains("fast-but-slow 44.0/60 fps"));
    }

    #[test]
    fn sends_nothing_when_no_webhook_is_configured() {
        let (alerter, sink, _) = setup(false);
        alerter.report(&[SessionFrameRate::new("session-1", 1.0, 20)]);
        assert!(sent(&sink).is_empty());
    }

    #[test]
    fn repeats_only_after_the_cooldown_has_passed() {
        let (alerter, sink, clock) = setup(true);
        let slow = [SessionFrameRate::new("session-1", 4.0, 20)];
        alerter.report(&slow);
        clock.advance_to(Duration::from_secs(60));
        alerter.report(&slow);
        clock.advance_to(Duration::from_secs(120));
        alerter.report(&slow);
        assert_eq!(sent(&sink).len(), 1);
        clock.advance_to(Duration::from_secs(5 * 60));
        alerter.report(&slow);
        assert_eq!(sent(&sink).len(), 2);
    }

    #[test]
    fn reports_recovery_once_the_sessions_catch_up() {
        let (alerter, sink, _) = setup(true);
        alerter.report(&[SessionFrameRate::new("session-1", 4.0, 20)]);
        alerter.report(&[SessionFrameRate::new("session-1", 20.0, 20)]);
        alerter.report(&[SessionFrameRate::new("session-1", 20.0, 20)]);
        let recovered: Vec<_> = sent(&sink)
            .into_iter()
            .filter(|message| message.contains("recovered"))
            .collect();
        assert_eq!(recovered.len(), 1);
        assert_eq!(
            recovered[0],
            "Game loops recovered: all 1 session(s) are back above 75% of their tick rate."
        );
    }

    #[test]
    fn names_at_most_three_sessions_and_says_there_are_more() {
        let (alerter, sink, _) = setup(true);
        alerter.report(&[
            SessionFrameRate::new("session-1", 3.0, 20),
            SessionFrameRate::new("session-2", 2.0, 20),
            SessionFrameRate::new("session-3", 1.0, 20),
            SessionFrameRate::new("session-4", 4.0, 20),
        ]);
        assert!(
            sent(&sink)[0]
                .contains("session-3 1.0/20 fps, session-2 2.0/20 fps, session-1 3.0/20 fps, ...")
        );
    }
}
