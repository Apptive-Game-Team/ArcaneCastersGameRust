use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const FIRST_PING_TIMEOUT_THRESHOLD: Duration = Duration::from_secs(30);
const PING_TIMEOUT_THRESHOLD: Duration = Duration::from_secs(30);

/// What the checker observed about a user. Java reports these through `onNonPing` and `onPing`
/// callbacks fired from a scheduler thread; the session thread polls them here instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PingEvent {
    /// No ping arrived within the threshold.
    NonPing(i64),
    /// A user that had timed out pinged again.
    Recovered(i64),
}

/// Tracks the last ping of the two players of a session. Time is passed in so tests do not sleep.
#[derive(Debug)]
pub struct PingChecker {
    deadlines: HashMap<i64, Instant>,
    non_ping_users: HashSet<i64>,
}

impl PingChecker {
    pub fn new(user_id1: i64, user_id2: i64, now: Instant) -> Self {
        let mut checker = Self {
            deadlines: HashMap::new(),
            non_ping_users: HashSet::new(),
        };
        checker.schedule(user_id1, FIRST_PING_TIMEOUT_THRESHOLD, now);
        checker.schedule(user_id2, FIRST_PING_TIMEOUT_THRESHOLD, now);
        checker
    }

    pub fn ping(&mut self, user_id: i64, now: Instant) -> Option<PingEvent> {
        self.ping_with_threshold(user_id, PING_TIMEOUT_THRESHOLD, now)
    }

    pub fn ping_with_threshold(
        &mut self,
        user_id: i64,
        threshold: Duration,
        now: Instant,
    ) -> Option<PingEvent> {
        if user_id < 0 {
            return None;
        }
        let recovered = self.non_ping_users.remove(&user_id);
        self.schedule(user_id, threshold, now);
        recovered.then_some(PingEvent::Recovered(user_id))
    }

    /// Returns the users whose deadline has passed and marks them as non-pinging. Each user is
    /// reported once until they ping again.
    pub fn poll_timeouts(&mut self, now: Instant) -> Vec<PingEvent> {
        let mut expired: Vec<i64> = self
            .deadlines
            .iter()
            .filter(|(_, deadline)| **deadline <= now)
            .map(|(user_id, _)| *user_id)
            .collect();
        expired.sort_unstable();
        for user_id in &expired {
            self.deadlines.remove(user_id);
            self.non_ping_users.insert(*user_id);
        }
        expired.into_iter().map(PingEvent::NonPing).collect()
    }

    /// Cancels every pending timeout so none outlives the match.
    pub fn is_disconnected(&self, user_id: i64) -> bool {
        self.non_ping_users.contains(&user_id)
    }

    pub fn close(&mut self) {
        self.deadlines.clear();
        self.non_ping_users.clear();
    }

    fn schedule(&mut self, user_id: i64, threshold: Duration, now: Instant) {
        if user_id < 0 {
            return;
        }
        self.deadlines.insert(user_id, now + threshold);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_out_then_recovers() {
        let t0 = Instant::now();
        let mut checker = PingChecker::new(1, 2, t0);
        assert!(
            checker
                .poll_timeouts(t0 + Duration::from_secs(29))
                .is_empty()
        );
        checker.ping(1, t0 + Duration::from_secs(29));
        assert_eq!(
            checker.poll_timeouts(t0 + Duration::from_secs(31)),
            vec![PingEvent::NonPing(2)]
        );
        assert!(checker.is_disconnected(2));
        assert!(
            checker
                .poll_timeouts(t0 + Duration::from_secs(32))
                .is_empty()
        );
        assert_eq!(
            checker.ping(2, t0 + Duration::from_secs(33)),
            Some(PingEvent::Recovered(2))
        );
        assert_eq!(checker.ping(2, t0 + Duration::from_secs(34)), None);
        assert!(!checker.is_disconnected(2));
    }

    #[test]
    fn negative_user_is_ignored() {
        let t0 = Instant::now();
        let mut checker = PingChecker::new(-1, 2, t0);
        assert_eq!(checker.ping(-1, t0), None);
        assert_eq!(
            checker.poll_timeouts(t0 + Duration::from_secs(60)),
            vec![PingEvent::NonPing(2)]
        );
    }
}
