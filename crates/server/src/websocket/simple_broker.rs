//! In-memory STOMP broker for `/topic`, `/queue` and `/game`, after Spring's
//! `SimpleBrokerMessageHandler` and `SimpMessagingTemplate`.
//!
//! Publishing is synchronous and never blocks on a socket: each connection has an unbounded
//! queue drained by its own writer task, so a game loop thread can publish without a runtime.
//! A connection whose queue holds more than [`SEND_BUFFER_SIZE_LIMIT`] bytes is closed, which is
//! Spring's `ConcurrentWebSocketSessionDecorator` with the default 512 KiB limit and the
//! TERMINATE overflow strategy.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use ac_protocol::stomp::{Command, Frame, encode};
use serde::Serialize;
use tokio::sync::mpsc;

/// `config.enableSimpleBroker("/topic", "/queue", "/game")`, normalized with a trailing `/`.
pub const BROKER_DESTINATION_PREFIXES: [&str; 3] = ["/topic/", "/queue/", "/game/"];

/// Spring's default `sendBufferSizeLimit`.
pub const SEND_BUFFER_SIZE_LIMIT: usize = 512 * 1024;

/// Spring's `CloseStatus.SESSION_NOT_RELIABLE`.
pub const CLOSE_SESSION_NOT_RELIABLE: u16 = 4500;

/// Spring numbers outbound messages with one process-wide counter.
static MESSAGE_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn is_broker_destination(destination: &str) -> bool {
    BROKER_DESTINATION_PREFIXES
        .iter()
        .any(|prefix| destination.starts_with(prefix))
}

/// What a connection's writer task receives.
#[derive(Debug)]
pub enum Outbound {
    Frame(Vec<u8>),
    Close { code: u16, reason: String },
}

/// The sending half of one WebSocket connection.
#[derive(Debug, Clone)]
pub struct ConnectionHandle {
    sender: mpsc::UnboundedSender<Outbound>,
    queued_bytes: Arc<AtomicUsize>,
    terminated: Arc<AtomicBool>,
}

impl ConnectionHandle {
    pub fn new(sender: mpsc::UnboundedSender<Outbound>) -> ConnectionHandle {
        ConnectionHandle {
            sender,
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            terminated: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Queues an encoded frame. Returns false when the connection is gone or was just closed
    /// for exceeding the send buffer limit.
    pub fn send(&self, bytes: Vec<u8>) -> bool {
        if self.terminated.load(Ordering::Acquire) {
            return false;
        }
        let length = bytes.len();
        let queued = self.queued_bytes.fetch_add(length, Ordering::AcqRel) + length;
        if queued > SEND_BUFFER_SIZE_LIMIT {
            self.terminate(
                CLOSE_SESSION_NOT_RELIABLE,
                format!("Buffer size {queued} bytes exceeds the send-buffer limit"),
            );
            return false;
        }
        self.sender.send(Outbound::Frame(bytes)).is_ok()
    }

    /// The writer calls this after a frame of `length` bytes left the queue.
    pub fn sent(&self, length: usize) {
        self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
    }

    pub fn terminate(&self, code: u16, reason: String) {
        if !self.terminated.swap(true, Ordering::AcqRel) {
            tracing::warn!("[WebSocket] Closing session: {reason}");
            let _ = self.sender.send(Outbound::Close { code, reason });
        }
    }
}

#[derive(Debug, Clone)]
struct Subscriber {
    session_id: String,
    subscription_id: String,
}

#[derive(Debug, Default)]
struct BrokerState {
    connections: HashMap<String, ConnectionHandle>,
    /// session id -> (subscription id -> destination)
    subscriptions: HashMap<String, HashMap<String, String>>,
    /// exact destination -> subscribers
    exact: HashMap<String, Vec<Subscriber>>,
    /// subscriptions whose destination is an Ant pattern (`*`, `**`, `?`)
    patterns: Vec<(String, Subscriber)>,
}

impl BrokerState {
    fn remove_subscription(&mut self, session_id: &str, subscription_id: &str) -> Option<String> {
        let destination = self
            .subscriptions
            .get_mut(session_id)?
            .remove(subscription_id)?;
        let matches = |subscriber: &Subscriber| {
            subscriber.session_id == session_id && subscriber.subscription_id == subscription_id
        };
        if is_pattern(&destination) {
            self.patterns.retain(|(_, subscriber)| !matches(subscriber));
        } else if let Some(subscribers) = self.exact.get_mut(&destination) {
            subscribers.retain(|subscriber| !matches(subscriber));
            if subscribers.is_empty() {
                self.exact.remove(&destination);
            }
        }
        Some(destination)
    }
}

#[derive(Debug, Default)]
pub struct SimpleBroker {
    state: RwLock<BrokerState>,
}

impl SimpleBroker {
    pub fn new() -> SimpleBroker {
        SimpleBroker::default()
    }

    pub fn register(&self, session_id: &str, connection: ConnectionHandle) {
        self.write()
            .connections
            .insert(session_id.to_string(), connection);
    }

    /// Drops the connection and every subscription it held.
    pub fn unregister(&self, session_id: &str) {
        let mut state = self.write();
        state.connections.remove(session_id);
        let subscription_ids: Vec<String> = state
            .subscriptions
            .get(session_id)
            .map(|subscriptions| subscriptions.keys().cloned().collect())
            .unwrap_or_default();
        for subscription_id in subscription_ids {
            state.remove_subscription(session_id, &subscription_id);
        }
        state.subscriptions.remove(session_id);
    }

    /// A SUBSCRIBE for a broker destination. A repeated id replaces the earlier subscription.
    pub fn subscribe(&self, session_id: &str, subscription_id: &str, destination: &str) {
        let mut state = self.write();
        state.remove_subscription(session_id, subscription_id);
        state
            .subscriptions
            .entry(session_id.to_string())
            .or_default()
            .insert(subscription_id.to_string(), destination.to_string());
        let subscriber = Subscriber {
            session_id: session_id.to_string(),
            subscription_id: subscription_id.to_string(),
        };
        if is_pattern(destination) {
            state.patterns.push((destination.to_string(), subscriber));
        } else {
            state
                .exact
                .entry(destination.to_string())
                .or_default()
                .push(subscriber);
        }
    }

    pub fn unsubscribe(&self, session_id: &str, subscription_id: &str) {
        self.write()
            .remove_subscription(session_id, subscription_id);
    }

    /// Delivers `body` as a MESSAGE to every subscription matching `destination`. Returns how
    /// many subscriptions it was queued for.
    pub fn send(&self, destination: &str, content_type: Option<&str>, body: &[u8]) -> usize {
        let state = self.read();
        let mut targets: Vec<&Subscriber> = state
            .exact
            .get(destination)
            .map(|subscribers| subscribers.iter().collect())
            .unwrap_or_default();
        targets.extend(
            state
                .patterns
                .iter()
                .filter(|(pattern, _)| ant_match(pattern, destination))
                .map(|(_, subscriber)| subscriber),
        );
        let mut delivered = 0;
        for subscriber in targets {
            let Some(connection) = state.connections.get(&subscriber.session_id) else {
                continue;
            };
            let message_id = format!(
                "{}-{}",
                subscriber.session_id,
                MESSAGE_ID_COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let mut frame = Frame::new(Command::Message).with_header("destination", destination);
            if let Some(content_type) = content_type {
                frame = frame.with_header("content-type", content_type);
            }
            let frame = frame
                .with_header("subscription", subscriber.subscription_id.clone())
                .with_header("message-id", message_id)
                .with_body(body.to_vec());
            if connection.send(encode(&frame)) {
                delivered += 1;
            }
        }
        delivered
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, BrokerState> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, BrokerState> {
        self.state.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `SimpMessagingTemplate.convertAndSend`: the publishing API the session code uses.
#[derive(Debug, Clone)]
pub struct SimpMessagingTemplate {
    broker: Arc<SimpleBroker>,
}

impl SimpMessagingTemplate {
    pub fn new(broker: Arc<SimpleBroker>) -> SimpMessagingTemplate {
        SimpMessagingTemplate { broker }
    }

    /// Serializes `payload` to JSON and sends it to `destination` with
    /// `content-type:application/json`. Callable from any thread.
    pub fn convert_and_send<T: Serialize + ?Sized>(
        &self,
        destination: &str,
        payload: &T,
    ) -> Result<usize, serde_json::Error> {
        let body = serde_json::to_vec(payload)?;
        Ok(self.send_json(destination, &body))
    }

    /// Sends an already serialized JSON body. Callable from any thread.
    pub fn send_json(&self, destination: &str, json: &[u8]) -> usize {
        self.broker
            .send(destination, Some("application/json"), json)
    }
}

fn is_pattern(destination: &str) -> bool {
    destination.contains(['*', '?'])
}

/// Spring's `AntPathMatcher` for destinations: `?` one character, `*` any characters within a
/// segment, `**` any number of segments.
pub fn ant_match(pattern: &str, path: &str) -> bool {
    let pattern_segments: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let path_segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match_segments(&pattern_segments, &path_segments)
        && pattern.starts_with('/') == path.starts_with('/')
}

fn match_segments(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| match_segments(rest, &path[skip..])),
        Some((first, rest)) => match path.split_first() {
            Some((segment, path_rest)) => {
                match_segment(first.as_bytes(), segment.as_bytes())
                    && match_segments(rest, path_rest)
            }
            None => false,
        },
    }
}

fn match_segment(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|skip| match_segment(rest, &text[skip..])),
        Some((b'?', rest)) => !text.is_empty() && match_segment(rest, &text[1..]),
        Some((c, rest)) => text.first() == Some(c) && match_segment(rest, &text[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_protocol::stomp::{Decoded, StompDecoder};

    fn connection() -> (ConnectionHandle, mpsc::UnboundedReceiver<Outbound>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (ConnectionHandle::new(sender), receiver)
    }

    fn decode(outbound: Outbound) -> Frame {
        let Outbound::Frame(bytes) = outbound else {
            panic!("expected a frame");
        };
        let mut items = StompDecoder::default().feed(&bytes).unwrap();
        let Some(Decoded::Frame(frame)) = items.pop() else {
            panic!("expected a frame");
        };
        frame
    }

    #[test]
    fn delivers_to_exact_and_pattern_subscribers_with_their_subscription_id() {
        let broker = SimpleBroker::new();
        let (left, mut left_rx) = connection();
        let (watcher, mut watcher_rx) = connection();
        broker.register("ws-1", left);
        broker.register("ws-2", watcher);
        broker.subscribe("ws-1", "frame-sub", "/game/s1/frameInfos/7");
        broker.subscribe("ws-2", "all", "/topic/**");
        let template = SimpMessagingTemplate::new(Arc::new(broker));

        assert_eq!(template.send_json("/game/s1/frameInfos/7", b"{\"a\":1}"), 1);
        let frame = decode(left_rx.try_recv().unwrap());
        assert_eq!(frame.command, Command::Message);
        assert_eq!(frame.header("subscription"), Some("frame-sub"));
        assert_eq!(frame.header("content-type"), Some("application/json"));
        assert!(frame.header("message-id").unwrap().starts_with("ws-1-"));
        assert_eq!(frame.body, b"{\"a\":1}");

        assert_eq!(template.convert_and_send("/topic/a/b", &[1, 2]).unwrap(), 1);
        assert_eq!(decode(watcher_rx.try_recv().unwrap()).body, b"[1,2]");
        assert!(left_rx.try_recv().is_err());
    }

    #[test]
    fn unsubscribe_and_unregister_stop_delivery() {
        let broker = SimpleBroker::new();
        let (handle, mut receiver) = connection();
        broker.register("ws-1", handle);
        broker.subscribe("ws-1", "a", "/game/s/frameInfos/0");
        broker.subscribe("ws-1", "b", "/game/s/frameInfos/0");
        assert_eq!(broker.send("/game/s/frameInfos/0", None, b"x"), 2);
        broker.unsubscribe("ws-1", "a");
        assert_eq!(broker.send("/game/s/frameInfos/0", None, b"x"), 1);
        broker.unregister("ws-1");
        assert_eq!(broker.send("/game/s/frameInfos/0", None, b"x"), 0);
        while receiver.try_recv().is_ok() {}
    }

    #[test]
    fn a_full_send_buffer_closes_the_connection() {
        let (handle, mut receiver) = connection();
        assert!(handle.send(vec![0; SEND_BUFFER_SIZE_LIMIT]));
        assert!(!handle.send(vec![0; 1]));
        assert!(matches!(receiver.try_recv(), Ok(Outbound::Frame(_))));
        assert!(matches!(
            receiver.try_recv(),
            Ok(Outbound::Close {
                code: CLOSE_SESSION_NOT_RELIABLE,
                ..
            })
        ));
        assert!(!handle.send(vec![0; 1]));
    }

    #[test]
    fn ant_patterns_match_like_spring() {
        assert!(ant_match("/topic/**", "/topic/a/b"));
        assert!(ant_match("/topic/**", "/topic"));
        assert!(ant_match("/game/*/frameInfos/0", "/game/s1/frameInfos/0"));
        assert!(!ant_match("/game/*/frameInfos/0", "/game/s1/frameInfos/1"));
        assert!(ant_match("/queue/a?", "/queue/ab"));
        assert!(!ant_match("/queue/a?", "/queue/abc"));
    }

    #[test]
    fn broker_prefixes_need_a_segment_boundary() {
        assert!(is_broker_destination("/game/s1/frameInfos/0"));
        assert!(is_broker_destination("/topic/news"));
        assert!(!is_broker_destination("/gamex/s1"));
        assert!(!is_broker_destination("/app/game/input/s1/1"));
    }
}
