//! STOMP over a real WebSocket, framed the way the two Unity transports frame it.

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_game_server::app_state::AppHooks;
use ac_game_server::auth::domain::principal_details::PrincipalDetails;
use ac_game_server::game::controller::input_controller::InputHooks;
use ac_game_server::websocket::stomp_session::INBOUND_CHANNEL_FAILURE;
use ac_protocol::stomp::{Command, Decoded, Frame, StompDecoder};
use futures_util::{SinkExt, StreamExt};
use support::{TestApp, player_token, start_app};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Client {
    socket: Socket,
    decoder: StompDecoder,
    pending: Vec<Frame>,
}

impl Client {
    async fn open(app: &TestApp, token: &str) -> Client {
        let (socket, _) = connect_async(app.ws_url(token)).await.unwrap();
        Client {
            socket,
            decoder: StompDecoder::default(),
            pending: Vec::new(),
        }
    }

    async fn send_raw(&mut self, text: &str) {
        self.socket.send(Message::Text(text.into())).await.unwrap();
    }

    /// The native transport's CONNECT.
    async fn connect(&mut self, token: &str) -> Frame {
        self.send_raw(&format!(
            "CONNECT\naccept-version:1.2\nAuthorization:Bearer {token}\n\n\0"
        ))
        .await;
        self.next().await
    }

    async fn next(&mut self) -> Frame {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if !self.pending.is_empty() {
                    return self.pending.remove(0);
                }
                let message = self.socket.next().await.unwrap().unwrap();
                let data = match message {
                    Message::Text(text) => text.as_bytes().to_vec(),
                    Message::Binary(bytes) => bytes.to_vec(),
                    other => panic!("unexpected message {other:?}"),
                };
                for item in self.decoder.feed(&data).unwrap() {
                    if let Decoded::Frame(frame) = item {
                        self.pending.push(frame);
                    }
                }
            }
        })
        .await
        .expect("no frame within 5 seconds")
    }

    async fn expect_closed(&mut self) {
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(message) = self.socket.next().await {
                match message {
                    Ok(Message::Close(_)) | Err(_) => return,
                    Ok(_) => {}
                }
            }
        })
        .await;
        assert!(result.is_ok(), "socket was not closed");
    }
}

async fn eventually(mut condition: impl FnMut() -> bool) {
    for _ in 0..100 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition never became true");
}

#[derive(Default)]
struct RecordingInput(Mutex<Vec<(String, i64, String)>>);

impl InputHooks for RecordingInput {
    fn handle_input(
        &self,
        session_id: &str,
        user_id: i64,
        _principal: &PrincipalDetails,
        payload: &[u8],
    ) -> anyhow::Result<()> {
        self.0.lock().unwrap().push((
            session_id.to_string(),
            user_id,
            String::from_utf8_lossy(payload).to_string(),
        ));
        Ok(())
    }
}

#[tokio::test]
async fn the_handshake_needs_a_valid_token() {
    let app = start_app(AppHooks::default(), &[]).await;
    assert!(connect_async(app.ws_url("garbage")).await.is_err());
    assert!(
        connect_async(format!("ws://{}/ws", app.address))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn native_client_connects_subscribes_and_receives_frames() {
    let app = start_app(AppHooks::default(), &[]).await;
    let token = player_token(7);
    let mut client = Client::open(&app, &token).await;

    let connected = client.connect(&token).await;
    assert_eq!(connected.command, Command::Connected);
    assert_eq!(connected.header("version"), Some("1.2"));
    assert_eq!(connected.header("heart-beat"), Some("0,0"));
    assert_eq!(connected.header("user-name"), Some("user7"));

    // The native client unsubscribes the lobby subscription it may never have made.
    client.send_raw("UNSUBSCRIBE\nid:match-sub\n\n\0").await;
    client
        .send_raw("SUBSCRIBE\ndestination:/game/s1/frameInfos/7\nid:frame-sub\n\n\0")
        .await;
    let registry = app.state.spectator_registry.clone();
    eventually(|| registry.has_subscribers("/game/s1/frameInfos/7")).await;

    let delivered = app
        .state
        .messaging_template
        .convert_and_send(
            "/game/s1/frameInfos/7",
            &serde_json::json!({"type": "frame"}),
        )
        .unwrap();
    assert_eq!(delivered, 1);
    let message = client.next().await;
    assert_eq!(message.command, Command::Message);
    assert_eq!(message.header("subscription"), Some("frame-sub"));
    assert_eq!(message.header("destination"), Some("/game/s1/frameInfos/7"));
    assert_eq!(message.header("content-type"), Some("application/json"));
    assert_eq!(message.body, br#"{"type":"frame"}"#);

    client.send_raw("DISCONNECT\nreceipt:bye\n\n\0").await;
    let receipt = client.next().await;
    assert_eq!(receipt.command, Command::Receipt);
    assert_eq!(receipt.header("receipt-id"), Some("bye"));
    client.expect_closed().await;
    eventually(|| !registry.has_subscribers("/game/s1/frameInfos/7")).await;
}

#[tokio::test]
async fn stompjs_client_negotiates_1_1_and_may_split_frames() {
    let app = start_app(AppHooks::default(), &[]).await;
    let token = player_token(3);
    let mut client = Client::open(&app, &token).await;
    client
        .send_raw(&format!(
            "CONNECT\nAuthorization:Bearer {token}\naccept-version:1.1,1.0\nheart-beat:10000,10000\n\n\0"
        ))
        .await;
    let connected = client.next().await;
    assert_eq!(connected.header("version"), Some("1.1"));
    assert_eq!(connected.header("heart-beat"), Some("0,0"));

    client.send_raw("SUBSCRIBE\nid:frame-sub\ndesti").await;
    client
        .send_raw("nation:/game/s2/frameInfos/0\n\n\0\n")
        .await;
    let registry = app.state.spectator_registry.clone();
    eventually(|| registry.get_subscriber_count("/game/s2/frameInfos/0") == 1).await;

    app.state
        .messaging_template
        .send_json("/game/s2/frameInfos/0", b"{}");
    assert_eq!(client.next().await.body, b"{}");
}

#[tokio::test]
async fn input_reaches_the_hook_only_for_the_callers_own_user_id() {
    let input = Arc::new(RecordingInput::default());
    let hooks = AppHooks {
        input: input.clone(),
        ..AppHooks::default()
    };
    let app = start_app(hooks, &[]).await;
    let token = player_token(7);
    let mut client = Client::open(&app, &token).await;
    client.connect(&token).await;

    let body = r#"{"type":"ping"}"#;
    client
        .send_raw(&format!(
            "SEND\ndestination:/app/game/input/s1/8\ncontent-type:application/json\n\n{body}\0"
        ))
        .await;
    client
        .send_raw(&format!(
            "SEND\ndestination:/app/game/input/s1/7\ncontent-type:application/json\n\n{body}\0"
        ))
        .await;
    let recorded = input.clone();
    eventually(|| !recorded.0.lock().unwrap().is_empty()).await;
    let recorded = input.0.lock().unwrap().clone();
    assert_eq!(recorded, vec![("s1".to_string(), 7, body.to_string())]);
}

#[tokio::test]
async fn connect_without_a_bearer_token_answers_error() {
    let app = start_app(AppHooks::default(), &[]).await;
    let token = player_token(7);
    let mut client = Client::open(&app, &token).await;
    client.send_raw("CONNECT\naccept-version:1.2\n\n\0").await;
    let error = client.next().await;
    assert_eq!(error.command, Command::Error);
    assert_eq!(error.header("message"), Some(INBOUND_CHANNEL_FAILURE));

    // The connection stays open, as in Spring, and a proper CONNECT still works.
    let connected = client.connect(&token).await;
    assert_eq!(connected.command, Command::Connected);
}

#[tokio::test]
async fn wildcard_game_subscriptions_are_denied() {
    let app = start_app(AppHooks::default(), &[]).await;
    let token = player_token(7);
    let mut client = Client::open(&app, &token).await;
    client.connect(&token).await;
    client
        .send_raw("SUBSCRIBE\ndestination:/game/**\nid:all\n\n\0")
        .await;
    let error = client.next().await;
    assert_eq!(error.command, Command::Error);
    assert!(!app.state.spectator_registry.has_subscribers("/game/**"));
}

#[tokio::test]
async fn shutdown_closes_open_sessions() {
    let app = start_app(AppHooks::default(), &[]).await;
    let token = player_token(7);
    let mut client = Client::open(&app, &token).await;
    client.connect(&token).await;
    app.stop();
    client.expect_closed().await;
}

#[tokio::test]
async fn a_client_send_to_a_broker_destination_never_reaches_the_subscribers() {
    let app = start_app(AppHooks::default(), &[]).await;
    let victim_token = player_token(7);
    let mut victim = Client::open(&app, &victim_token).await;
    victim.connect(&victim_token).await;
    victim
        .send_raw("SUBSCRIBE\ndestination:/game/s3/frameInfos/7\nid:frame-sub\n\n\0")
        .await;
    let registry = app.state.spectator_registry.clone();
    eventually(|| registry.has_subscribers("/game/s3/frameInfos/7")).await;

    let attacker_token = player_token(8);
    let mut attacker = Client::open(&app, &attacker_token).await;
    attacker.connect(&attacker_token).await;
    attacker
        .send_raw("SEND\ndestination:/game/s3/frameInfos/7\n\n{\"type\":\"result\"}\0")
        .await;
    // Frames are handled in order, so the receipt proves the SEND was processed before the
    // server publishes below.
    attacker.send_raw("DISCONNECT\nreceipt:done\n\n\0").await;
    assert_eq!(attacker.next().await.command, Command::Receipt);
    // The server's own publish is the first and only message the victim receives.
    app.state
        .messaging_template
        .convert_and_send(
            "/game/s3/frameInfos/7",
            &serde_json::json!({"type": "frame"}),
        )
        .unwrap();
    let message = victim.next().await;
    assert_eq!(message.body, br#"{"type":"frame"}"#);
}
