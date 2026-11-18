use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub const START_PROTOCOL_VERSION: i32 = 1;
pub const PREPARATION_TIMEOUT: Duration = Duration::from_secs(180);
pub const COUNTDOWN_DURATION: Duration = Duration::from_secs(3);
type Reply = Arc<dyn Fn(&Value) + Send + Sync>;

struct Participant {
    connection: String,
    epoch: String,
    reply: Reply,
    connected: bool,
    frame_subscribed: bool,
    scene_ready: bool,
    snapshot: Option<Value>,
    snapshot_token: Option<String>,
    applied: bool,
}

struct State {
    participants: HashMap<i64, Option<Participant>>,
    load_game: bool,
    running: bool,
    countdown_started: Option<Instant>,
    countdown: i32,
    cancelled: Option<&'static str>,
    next_publish: Instant,
}

/// 연결과 ACK를 같은 잠금으로 처리해 끊어진 연결의 준비 완료로 시작하지 않는다.
pub struct StartGate {
    state: Mutex<State>,
    deadline: Instant,
}

impl StartGate {
    pub fn new(users: impl IntoIterator<Item = i64>, now: Instant) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                participants: users
                    .into_iter()
                    .filter(|id| *id > 0)
                    .map(|id| (id, None))
                    .collect(),
                load_game: false,
                running: false,
                countdown_started: None,
                countdown: 0,
                cancelled: None,
                next_publish: now,
            }),
            deadline: now + PREPARATION_TIMEOUT,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn contains(&self, user: i64) -> bool {
        self.lock().participants.contains_key(&user)
    }

    pub fn is_running(&self) -> bool {
        self.lock().running
    }

    pub fn cancellation(&self) -> Option<&'static str> {
        self.lock().cancelled
    }

    pub fn register(&self, user: i64, connection: &str, reply: Reply) {
        let mut state = self.lock();
        let Some(slot) = state.participants.get_mut(&user) else {
            return;
        };
        *slot = Some(Participant {
            connection: connection.to_string(),
            epoch: uuid::Uuid::new_v4().to_string(),
            reply,
            connected: false,
            frame_subscribed: false,
            scene_ready: false,
            snapshot: None,
            snapshot_token: None,
            applied: false,
        });
        if !state.running {
            state.countdown_started = None;
            state.countdown = 0;
        }
        state.next_publish = Instant::now();
        self.publish(&state);
    }

    pub fn disconnect(&self, connection: &str) {
        let mut state = self.lock();
        let mut changed = false;
        for slot in state.participants.values_mut() {
            if slot.as_ref().is_some_and(|p| p.connection == connection) {
                *slot = None;
                changed = true;
            }
        }
        if changed && !state.running {
            state.countdown_started = None;
            state.countdown = 0;
        }
        self.publish(&state);
    }

    pub fn frame_subscription(&self, user: i64, connection: &str, subscribed: bool) {
        let mut state = self.lock();
        let mut changed = false;
        if let Some(Some(p)) = state.participants.get_mut(&user) {
            if p.connection == connection {
                changed = true;
                p.frame_subscribed = subscribed;
                if !subscribed {
                    p.scene_ready = false;
                    p.snapshot = None;
                    p.snapshot_token = None;
                    p.applied = false;
                }
            }
        }
        if changed && !subscribed && !state.running {
            state.countdown_started = None;
            state.countdown = 0;
        }
    }

    pub fn current(&self, user: i64, connection: &str) -> bool {
        self.lock()
            .participants
            .get(&user)
            .and_then(Option::as_ref)
            .is_some_and(|p| p.connection == connection && p.applied)
    }

    pub fn receive(&self, user: i64, connection: &str, message: &Value, now: Instant) {
        let mut state = self.lock();
        self.expire(&mut state, now);
        if state.cancelled.is_some() {
            self.publish(&state);
            return;
        }
        let loading = state.load_game || state.running;
        let Some(Some(p)) = state.participants.get_mut(&user) else {
            return;
        };
        if p.connection != connection || message["epoch"].as_str() != Some(&p.epoch) {
            return;
        }
        match message["type"].as_str() {
            Some("connectionReady") => p.connected = true,
            Some("sceneReady") if loading && p.connected && p.frame_subscribed => {
                p.scene_ready = true
            }
            Some("startReady")
                if p.scene_ready
                    && p.snapshot.is_some()
                    && message["snapshotToken"].as_str() == p.snapshot_token.as_deref() =>
            {
                p.applied = true
            }
            Some("cancel") if !state.running => {
                state.cancelled = Some("CLIENT_PREPARATION_CANCELLED")
            }
            _ => {}
        }
        if state
            .participants
            .values()
            .all(|p| p.as_ref().is_some_and(|p| p.connected))
        {
            state.load_game = true;
        }
        self.publish(&state);
    }

    fn expire(&self, state: &mut State, now: Instant) {
        if !state.running && now >= self.deadline && state.cancelled.is_none() {
            state.cancelled = Some("CLIENT_PREPARATION_TIMEOUT");
        }
    }

    /// snapshot 생성과 시작 판정은 loop thread에서 실행한다.
    pub fn tick(&self, now: Instant, mut snapshot: impl FnMut(i64) -> Value) -> bool {
        let mut state = self.lock();
        self.expire(&mut state, now);
        if state.cancelled.is_some() {
            self.publish(&state);
            return false;
        }
        if now >= state.next_publish {
            state.next_publish = now + Duration::from_millis(500);
            for (user, slot) in &mut state.participants {
                if let Some(p) = slot.as_mut().filter(|p| p.scene_ready && !p.applied) {
                    if p.snapshot.is_none() {
                        p.snapshot = Some(snapshot(*user));
                        p.snapshot_token = Some(uuid::Uuid::new_v4().to_string());
                    }
                }
            }
            self.publish(&state);
        }
        if !state.running
            && state.load_game
            && state.participants.values().all(|p| {
                p.as_ref()
                    .is_some_and(|p| p.connected && p.frame_subscribed && p.applied)
            })
        {
            let started = *state.countdown_started.get_or_insert(now);
            let elapsed = now.saturating_duration_since(started);
            let previous = state.countdown;
            state.countdown = (3 - elapsed.as_secs() as i32).max(1);
            if elapsed >= COUNTDOWN_DURATION {
                state.running = true;
                tracing::info!("[SessionStart] 카운트다운 완료");
            }
            if state.countdown != previous || state.running {
                self.publish(&state);
            }
        }
        state.running
    }

    pub fn fail(&self) {
        let mut state = self.lock();
        if !state.running && state.cancelled.is_none() {
            state.cancelled = Some("START_FAILED");
        }
        self.publish(&state);
    }

    fn publish(&self, state: &State) {
        for p in state.participants.values().filter_map(Option::as_ref) {
            let phase = if state.cancelled.is_some() {
                "cancelled"
            } else if state.running && p.applied {
                "running"
            } else if !state.running && state.countdown_started.is_some() {
                "countdown"
            } else if p.snapshot.is_some() && !p.applied {
                "snapshot"
            } else if state.load_game || state.running {
                "loadGame"
            } else {
                "waiting"
            };
            (p.reply)(
                &json!({"type":"sessionStart", "version":START_PROTOCOL_VERSION, "countdown":state.countdown,
                "phase":phase, "epoch":p.epoch, "snapshotToken":p.snapshot_token,
                "snapshot":if p.applied { None } else { p.snapshot.as_ref() },
                "remainingMs":self.deadline.saturating_duration_since(Instant::now()).as_millis() as u64,
                "reason":state.cancelled}),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn register(gate: &StartGate, user: i64, connection: &str) -> Arc<Mutex<Vec<Value>>> {
        let messages = Arc::new(Mutex::new(Vec::new()));
        let target = messages.clone();
        gate.register(
            user,
            connection,
            Arc::new(move |value| target.lock().unwrap().push(value.clone())),
        );
        messages
    }

    fn send(
        gate: &StartGate,
        user: i64,
        connection: &str,
        kind: &str,
        messages: &Mutex<Vec<Value>>,
        now: Instant,
    ) {
        let epoch = messages.lock().unwrap().last().unwrap()["epoch"].clone();
        let token = messages.lock().unwrap().last().unwrap()["snapshotToken"].clone();
        gate.receive(
            user,
            connection,
            &json!({"type":kind,"epoch":epoch,"snapshotToken":token}),
            now,
        );
    }

    #[test]
    fn waits_for_both_scenes_and_snapshot_acks_and_starts_once() {
        let now = Instant::now();
        let gate = StartGate::new([1, 2], now);
        let left = register(&gate, 1, "a");
        let right = register(&gate, 2, "b");
        send(&gate, 1, "a", "connectionReady", &left, now);
        assert_eq!(left.lock().unwrap().last().unwrap()["phase"], "waiting");
        send(&gate, 2, "b", "connectionReady", &right, now);
        send(&gate, 1, "a", "sceneReady", &left, now);
        assert!(!gate.tick(now, |_| json!({})));
        for (user, conn, messages) in [(1, "a", &left), (2, "b", &right)] {
            gate.frame_subscription(user, conn, true);
            send(&gate, user, conn, "sceneReady", messages, now);
        }
        assert!(!gate.tick(now + Duration::from_secs(1), |_| json!({"frame":0})));
        send(&gate, 1, "a", "startReady", &left, now);
        assert!(!gate.tick(now, |_| json!({})));
        send(&gate, 2, "b", "startReady", &right, now);
        assert!(!gate.tick(now, |_| json!({})));
        assert!(gate.tick(now + COUNTDOWN_DURATION, |_| json!({})));
        assert!(gate.tick(now + PREPARATION_TIMEOUT, |_| json!({})));
        assert_eq!(gate.cancellation(), None);
    }

    #[test]
    fn reconnect_invalidates_old_ack_and_old_disconnect_does_not_remove_new_connection() {
        let now = Instant::now();
        let gate = StartGate::new([1, -1], now);
        let old = register(&gate, 1, "old");
        send(&gate, 1, "old", "connectionReady", &old, now);
        gate.frame_subscription(1, "old", true);
        send(&gate, 1, "old", "sceneReady", &old, now);
        gate.tick(now + Duration::from_secs(1), |_| json!({}));
        let current = register(&gate, 1, "new");
        send(&gate, 1, "old", "startReady", &old, now);
        gate.disconnect("old");
        assert!(!gate.tick(now, |_| json!({})));
        assert!(!gate.current(1, "old"));
        assert_eq!(current.lock().unwrap().last().unwrap()["phase"], "loadGame");
    }

    #[test]
    fn deadline_is_not_extended_by_reconnect_and_cannot_start_at_deadline() {
        let now = Instant::now();
        let gate = StartGate::new([1, -1], now);
        let messages = register(&gate, 1, "a");
        send(&gate, 1, "a", "connectionReady", &messages, now);
        gate.frame_subscription(1, "a", true);
        send(&gate, 1, "a", "sceneReady", &messages, now);
        gate.tick(now + Duration::from_secs(1), |_| json!({}));
        send(
            &gate,
            1,
            "a",
            "startReady",
            &messages,
            now + PREPARATION_TIMEOUT,
        );
        assert!(!gate.tick(now + PREPARATION_TIMEOUT, |_| json!({})));
        assert_eq!(gate.cancellation(), Some("CLIENT_PREPARATION_TIMEOUT"));
    }

    #[test]
    fn snapshot_is_immutable_until_ack_and_a_replaced_subscription_needs_a_new_token() {
        let now = Instant::now();
        let gate = StartGate::new([1, -1], now);
        let messages = register(&gate, 1, "a");
        send(&gate, 1, "a", "connectionReady", &messages, now);
        gate.frame_subscription(1, "a", true);
        send(&gate, 1, "a", "sceneReady", &messages, now);
        gate.tick(now + Duration::from_secs(1), |_| json!({"frame":0}));
        let original = messages.lock().unwrap().last().unwrap().clone();
        gate.tick(now + Duration::from_secs(2), |_| json!({"frame":999}));
        assert_eq!(
            messages.lock().unwrap().last().unwrap()["snapshot"],
            original["snapshot"]
        );
        gate.frame_subscription(1, "a", false);
        gate.frame_subscription(1, "a", true);
        send(&gate, 1, "a", "sceneReady", &messages, now);
        gate.tick(now + Duration::from_secs(3), |_| json!({"frame":1}));
        let current = messages.lock().unwrap().last().unwrap().clone();
        assert_ne!(current["snapshotToken"], original["snapshotToken"]);
        gate.receive(1,"a",&json!({"type":"startReady","epoch":original["epoch"],"snapshotToken":original["snapshotToken"]}),now);
        assert!(!gate.tick(now, |_| json!({})));
        send(&gate, 1, "a", "startReady", &messages, now);
        assert!(!gate.tick(now, |_| json!({})));
        assert!(gate.tick(now + COUNTDOWN_DURATION, |_| json!({})));
    }

    #[test]
    fn counts_down_three_two_one_and_disconnect_cancels_the_countdown() {
        let now = Instant::now();
        let gate = StartGate::new([1, -1], now);
        let messages = register(&gate, 1, "a");
        send(&gate, 1, "a", "connectionReady", &messages, now);
        gate.frame_subscription(1, "a", true);
        send(&gate, 1, "a", "sceneReady", &messages, now);
        gate.tick(now + Duration::from_secs(1), |_| json!({}));
        send(
            &gate,
            1,
            "a",
            "startReady",
            &messages,
            now + Duration::from_secs(1),
        );
        let countdown = now + Duration::from_secs(2);
        for second in 0..3 {
            assert!(!gate.tick(countdown + Duration::from_secs(second), |_| json!({})));
            let message = messages.lock().unwrap().last().unwrap().clone();
            assert_eq!(message["phase"], "countdown");
            assert_eq!(message["countdown"], 3 - second);
        }
        gate.disconnect("a");
        assert!(!gate.tick(countdown + COUNTDOWN_DURATION, |_| json!({})));
        let replacement = register(&gate, 1, "b");
        send(
            &gate,
            1,
            "b",
            "connectionReady",
            &replacement,
            countdown + COUNTDOWN_DURATION,
        );
        gate.frame_subscription(1, "b", true);
        send(
            &gate,
            1,
            "b",
            "sceneReady",
            &replacement,
            countdown + COUNTDOWN_DURATION,
        );
        gate.tick(countdown + Duration::from_secs(4), |_| json!({}));
        send(
            &gate,
            1,
            "b",
            "startReady",
            &replacement,
            countdown + Duration::from_secs(4),
        );
        assert!(!gate.tick(countdown + Duration::from_secs(4), |_| json!({})));
        assert_eq!(replacement.lock().unwrap().last().unwrap()["countdown"], 3);
        assert!(gate.tick(countdown + Duration::from_secs(7), |_| json!({})));
    }
}
