//! One STOMP session over one WebSocket connection, after Spring's `StompSubProtocolHandler`
//! with the simple broker behind it.
//!
//! Inbound frames go through the same steps as Spring's `clientInboundChannel`:
//! 1. interceptors: [`jwt_channel_interceptor`] on CONNECT, then the playground guard on
//!    SUBSCRIBE and SEND. A failure answers Spring's generic ERROR frame and leaves the
//!    connection open, as Spring does;
//! 2. subscription events for the [`SpectatorSubscriptionRegistry`];
//! 3. the broker (`/topic`, `/queue`, `/game`) or the application handlers (`/app`).
//!
//! Heart-beats: the simple broker runs without a task scheduler in Java, so CONNECTED always
//! answers `heart-beat:0,0` and neither side sends heart-beats. EOLs from the client are
//! accepted and ignored.
//!
//! [`jwt_channel_interceptor`]: crate::websocket::jwt_channel_interceptor
//! [`SpectatorSubscriptionRegistry`]: crate::websocket::spectator_subscription_registry::SpectatorSubscriptionRegistry

use crate::session::start_gate::StartGate;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ac_protocol::stomp::{Command, Decoded, Frame, StompDecoder, encode};
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;

use crate::app_state::AppState;
use crate::auth::domain::principal_details::PrincipalDetails;
use crate::game::controller::input_controller;
use crate::playground::playground_subscription_guard;
use crate::websocket::jwt_channel_interceptor::pre_send_connect;
use crate::websocket::simple_broker::{ConnectionHandle, Outbound, is_broker_destination};

/// `setApplicationDestinationPrefixes("/app")`.
pub const APPLICATION_DESTINATION_PREFIX: &str = "/app";

/// The `message` header Spring writes when an interceptor rejects a client frame: the
/// interceptor's exception is wrapped in a `MessageDeliveryException` with this text.
pub const INBOUND_CHANNEL_FAILURE: &str =
    "Failed to send message to ExecutorSubscribableChannel[clientInboundChannel]";

const CLOSE_NORMAL: u16 = 1000;
const CLOSE_GOING_AWAY: u16 = 1001;
const WRITER_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
enum Flow {
    Continue,
    Close,
}

struct StompSession {
    id: String,
    user: Option<PrincipalDetails>,
    state: AppState,
    connection: ConnectionHandle,
    start_subscriptions: HashMap<String, (Arc<StartGate>, i64, bool)>,
}

pub async fn run(socket: WebSocket, state: AppState) {
    let session_id = uuid::Uuid::new_v4().to_string();
    let (mut sink, mut stream) = socket.split();
    let (sender, mut receiver) = mpsc::unbounded_channel::<Outbound>();
    let connection = ConnectionHandle::new(sender);
    state.broker.register(&session_id, connection.clone());

    let writer_connection = connection.clone();
    let writer = tokio::spawn(async move {
        while let Some(outbound) = receiver.recv().await {
            match outbound {
                Outbound::Frame(bytes) => {
                    let length = bytes.len();
                    let message = match String::from_utf8(bytes) {
                        Ok(text) => Message::Text(text.into()),
                        Err(error) => Message::Binary(error.into_bytes().into()),
                    };
                    let result = sink.send(message).await;
                    writer_connection.sent(length);
                    if result.is_err() {
                        break;
                    }
                }
                Outbound::Close { code, reason } => {
                    let frame = CloseFrame {
                        code,
                        reason: reason.into(),
                    };
                    let _ = sink.send(Message::Close(Some(frame))).await;
                    break;
                }
            }
        }
    });

    let mut session = StompSession {
        id: session_id.clone(),
        user: None,
        state: state.clone(),
        connection: connection.clone(),
        start_subscriptions: HashMap::new(),
    };
    let mut decoder = StompDecoder::default();
    let stopping = stopped(state.shutdown.clone());
    tokio::pin!(stopping);

    loop {
        tokio::select! {
            message = stream.next() => {
                let bytes = match message {
                    Some(Ok(Message::Text(text))) => text.as_bytes().to_vec(),
                    Some(Ok(Message::Binary(bytes))) => bytes.to_vec(),
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                };
                if session.on_bytes(&mut decoder, &bytes).await == Flow::Close {
                    break;
                }
            }
            () = &mut stopping => {
                connection.terminate(CLOSE_GOING_AWAY, "Server is shutting down".to_string());
                break;
            }
        }
    }

    state.broker.unregister(&session_id);
    state
        .spectator_registry
        .handle_disconnect(Some(&session_id));
    drop(session);
    drop(connection);
    let _ = tokio::time::timeout(WRITER_DRAIN_TIMEOUT, writer).await;
}

async fn stopped(mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let _ = shutdown.wait_for(|stopping| *stopping).await;
}

impl StompSession {
    async fn on_bytes(&mut self, decoder: &mut StompDecoder, bytes: &[u8]) -> Flow {
        let items = match decoder.feed(bytes) {
            Ok(items) => items,
            Err(error) => {
                tracing::error!(
                    "Failed to parse a WebSocket message in session {}. Sending STOMP ERROR to client: {error}",
                    self.id
                );
                self.send_error(&error.to_string());
                return Flow::Continue;
            }
        };
        for item in items {
            if let Decoded::Frame(frame) = item {
                if self.on_frame(frame).await == Flow::Close {
                    return Flow::Close;
                }
            }
        }
        Flow::Continue
    }

    async fn on_frame(&mut self, frame: Frame) -> Flow {
        if let Err(cause) = self.intercept(&frame).await {
            tracing::error!(
                "Failed to send message to MessageChannel in session {}: {cause}",
                self.id
            );
            self.send_error(INBOUND_CHANNEL_FAILURE);
            return Flow::Continue;
        }

        let flow = match frame.command {
            Command::Connect | Command::Stomp => {
                self.on_connect(&frame);
                Flow::Continue
            }
            Command::Subscribe => {
                self.on_subscribe(&frame);
                Flow::Continue
            }
            Command::Unsubscribe => {
                self.on_unsubscribe(&frame);
                Flow::Continue
            }
            Command::Send => {
                self.on_send(&frame);
                Flow::Continue
            }
            Command::Disconnect => Flow::Close,
            _ => Flow::Continue,
        };

        if let Some(receipt) = frame.receipt() {
            let receipt = Frame::new(Command::Receipt).with_header("receipt-id", receipt);
            self.connection.send(encode(&receipt));
        }
        if flow == Flow::Close {
            self.connection
                .terminate(CLOSE_NORMAL, "disconnect".to_string());
        }
        flow
    }

    /// The `clientInboundChannel` interceptors, in Java's registration order.
    async fn intercept(&mut self, frame: &Frame) -> Result<(), String> {
        if frame.command.is_connect() {
            let principal = pre_send_connect(frame, &self.state.jwt_provider)
                .await
                .map_err(|error| error.to_string())?;
            self.user = Some(principal);
        }
        playground_subscription_guard::pre_send(
            frame,
            self.user.as_ref(),
            self.state.hooks.playground.as_ref(),
        )
        .map_err(|error| error.to_string())
    }

    fn on_connect(&mut self, frame: &Frame) {
        let versions = frame.accept_versions();
        let version = if versions.contains(&"1.2") {
            Some("1.2")
        } else if versions.contains(&"1.1") {
            Some("1.1")
        } else if versions.is_empty() {
            None
        } else {
            self.send_error(&format!(
                "Unsupported STOMP version '[{}]'",
                versions.join(", ")
            ));
            return;
        };
        let mut connected = Frame::new(Command::Connected);
        if let Some(version) = version {
            connected = connected.with_header("version", version);
        }
        connected = connected.with_header("heart-beat", "0,0");
        if let Some(user) = &self.user {
            connected = connected.with_header("user-name", user.get_username());
        }
        self.connection.send(encode(&connected));
    }

    fn on_subscribe(&mut self, frame: &Frame) {
        self.state.spectator_registry.handle_subscribe(
            Some(&self.id),
            frame.subscription_id(),
            frame.destination(),
        );
        let (Some(subscription_id), Some(destination)) =
            (frame.subscription_id(), frame.destination())
        else {
            tracing::error!(
                "No subscription id or destination in SUBSCRIBE; session {}",
                self.id
            );
            return;
        };
        if let Some((gate, user, control)) = self.start_subscriptions.remove(subscription_id) {
            if control {
                gate.disconnect(&self.id);
            } else {
                gate.frame_subscription(user, &self.id, false);
            }
        }
        if let Some((session_id, kind, user)) = start_destination(destination) {
            let gate = self.state.hooks.input.start_gate(session_id);
            if kind == "start" || (gate.is_some() && user != 0) {
                if self.user.as_ref().and_then(PrincipalDetails::get_uid) != Some(user)
                    || gate.as_ref().is_none_or(|gate| !gate.contains(user))
                {
                    self.send_error(INBOUND_CHANNEL_FAILURE);
                    return;
                }
                let Some(gate) = gate else {
                    return;
                };
                if kind == "start" {
                    let target = self.connection.clone();
                    let destination = destination.to_string();
                    let subscription = subscription_id.to_string();
                    gate.register(
                        user,
                        &self.id,
                        Arc::new(move |value| {
                            if let Ok(body) = serde_json::to_vec(value) {
                                let frame = Frame::new(Command::Message)
                                    .with_header("destination", destination.clone())
                                    .with_header("subscription", subscription.clone())
                                    .with_header("content-type", "application/json")
                                    .with_header("message-id", uuid::Uuid::new_v4().to_string())
                                    .with_body(body);
                                target.send(encode(&frame));
                            }
                        }),
                    );
                } else {
                    gate.frame_subscription(user, &self.id, true);
                }
                self.start_subscriptions
                    .insert(subscription_id.to_string(), (gate, user, kind == "start"));
                if kind == "start" {
                    return;
                }
            }
        }
        if is_broker_destination(destination) {
            self.state
                .broker
                .subscribe(&self.id, subscription_id, destination);
        }
    }

    fn on_unsubscribe(&mut self, frame: &Frame) {
        if let Some((gate, user, control)) = frame
            .subscription_id()
            .and_then(|id| self.start_subscriptions.remove(id))
        {
            if control {
                gate.disconnect(&self.id);
            } else {
                gate.frame_subscription(user, &self.id, false);
            }
        }
        self.state
            .spectator_registry
            .handle_unsubscribe(Some(&self.id), frame.subscription_id());
        if let Some(subscription_id) = frame.subscription_id() {
            self.state.broker.unsubscribe(&self.id, subscription_id);
        }
    }

    fn on_send(&self, frame: &Frame) {
        let Some(destination) = frame.destination() else {
            return;
        };
        if let Some(application_destination) = destination
            .strip_prefix(APPLICATION_DESTINATION_PREFIX)
            .filter(|rest| rest.starts_with('/'))
        {
            if let Some(rest) = application_destination.strip_prefix("/game/start/") {
                if let Some((session_id, raw_user)) = rest.split_once('/') {
                    if let Ok(user) = raw_user.parse::<i64>() {
                        if self.user.as_ref().and_then(PrincipalDetails::get_uid) == Some(user) {
                            if let Some(gate) = self.state.hooks.input.start_gate(session_id) {
                                if let Ok(message) = serde_json::from_slice(&frame.body) {
                                    gate.receive(
                                        user,
                                        &self.id,
                                        &message,
                                        std::time::Instant::now(),
                                    );
                                }
                            }
                        }
                    }
                }
                return;
            }
            if let Some((session_id, raw_user)) =
                input_controller::match_input_destination(application_destination)
            {
                if let Some(gate) = self.state.hooks.input.start_gate(session_id) {
                    if !raw_user
                        .parse::<i64>()
                        .ok()
                        .is_some_and(|user| gate.is_running() && gate.current(user, &self.id))
                    {
                        return;
                    }
                }
            }
            let handled = input_controller::handle_input(
                application_destination,
                self.user.as_ref(),
                &frame.body,
                self.state.hooks.input.as_ref(),
            );
            if !handled {
                tracing::debug!("No handler for destination {destination}");
            }
        } else if is_broker_destination(destination) {
            // Deliberate difference from Java: Spring's simple broker relays a client SEND to its
            // own prefixes to every subscriber, so a player could push forged frames to the
            // opponent's `/game/...` stream. Only the server publishes there; the client sends
            // to `/app/...` alone, so dropping these changes nothing for a real client.
            tracing::warn!(
                "Dropped a client SEND to broker destination {destination}; user: {:?}",
                self.user.as_ref().and_then(|user| user.member_id)
            );
        }
    }

    fn send_error(&self, message: &str) {
        let error = Frame::new(Command::Error).with_header("message", message);
        self.connection.send(encode(&error));
    }
}

impl Drop for StompSession {
    fn drop(&mut self) {
        for (gate, _, _) in self.start_subscriptions.values() {
            gate.disconnect(&self.id);
        }
    }
}

fn start_destination(destination: &str) -> Option<(&str, &str, i64)> {
    let mut parts = destination.strip_prefix("/game/")?.split('/');
    let session = parts.next()?;
    let kind = parts.next()?;
    let user = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !matches!(kind, "start" | "frameInfos") {
        return None;
    }
    Some((session, kind, user))
}
