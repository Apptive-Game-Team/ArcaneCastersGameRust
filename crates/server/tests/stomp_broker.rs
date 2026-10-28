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

#[tokio::test]
async fn lockstep_admin_spectator_reads_frames_but_cannot_submit_or_complete() {
    let app = start_app(AppHooks::default(), &[]).await;
    let http = reqwest::Client::new();
    let start: serde_json::Value = http.post(format!("{}/api/server/lockstep-sessions", app.base_url()))
        .bearer_auth(support::server_token())
        .json(&serde_json::json!({"participants":[11,-2],"simulationVersion":"lockstep-v1","initialState":{"map":"River"}}))
        .send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    let id = start["sessionId"].as_str().unwrap();
    let url = format!("{}/api/lockstep/{id}", app.base_url());
    let admin = support::admin_token(99);
    let observed: serde_json::Value = http
        .get(&url)
        .bearer_auth(&admin)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(observed, start);
    for token in [
        player_token(99),
        support::admin_token(0),
        support::admin_token(-2),
        support::server_token(),
    ] {
        for path in [url.clone(), format!("{url}/frames?from=0")] {
            assert!(
                http.get(path)
                    .bearer_auth(&token)
                    .send()
                    .await
                    .unwrap()
                    .status()
                    .is_client_error()
            );
        }
    }
    let mut spectator = Client::open(&app, &admin).await;
    assert_eq!(spectator.connect(&admin).await.command, Command::Connected);
    spectator
        .send_raw(&format!(
            "SUBSCRIBE\nid:spectator\nreceipt:sub\ndestination:/game/lockstep/{id}\n\n\0"
        ))
        .await;
    assert_eq!(spectator.next().await.command, Command::Receipt);
    spectator
        .send_raw(&format!(
            "SEND\ndestination:/app/lockstep/{id}/input\n\n{{\"tick\":0,\"commands\":[]}}\0"
        ))
        .await;
    assert_eq!(spectator.next().await.command, Command::Error);
    assert_eq!(
        http.post(format!("{url}/complete"))
            .bearer_auth(&admin)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let token = player_token(11);
    let mut human = Client::open(&app, &token).await;
    human.connect(&token).await;
    human
        .send_raw(&format!(
            "SUBSCRIBE\nid:human\nreceipt:sub\ndestination:/game/lockstep/{id}\n\n\0"
        ))
        .await;
    assert_eq!(human.next().await.command, Command::Receipt);
    let mut frames = vec![];
    for tick in 0..3 {
        human.send_raw(&format!("SEND\ndestination:/app/lockstep/{id}/input\n\n{{\"tick\":{tick},\"commands\":[]}}\0")).await;
        let player_frame = human.next().await;
        let spectator_frame = spectator.next().await;
        assert_eq!(spectator_frame.command, Command::Message);
        assert_eq!(player_frame.body, spectator_frame.body);
        frames.push(serde_json::from_slice::<serde_json::Value>(&spectator_frame.body).unwrap());
    }
    let history: serde_json::Value = http
        .get(format!("{url}/frames?from=0"))
        .bearer_auth(&admin)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(history["frames"], serde_json::json!(frames));
    assert_eq!(history["confirmedCount"], 3);
    app.stop();
}

#[tokio::test]
async fn lockstep_confirms_human_bot_frames_over_websocket() {
    let app = start_app(AppHooks::default(), &[]).await;
    let http = reqwest::Client::new();
    let start: serde_json::Value = http
        .post(format!("{}/api/server/lockstep-sessions", app.base_url()))
        .bearer_auth(support::server_token())
        .json(&serde_json::json!({
            "participants":[11,-2],"simulationVersion":"lockstep-v1","initialState":{}
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = start["sessionId"].as_str().unwrap();
    let mut human = Client::open(&app, &player_token(11)).await;
    assert_eq!(
        human.connect(&player_token(11)).await.command,
        Command::Connected
    );
    human
        .send_raw(&format!(
            "SUBSCRIBE\nid:human\nreceipt:sub\ndestination:/game/lockstep/{id}\n\n\0"
        ))
        .await;
    assert_eq!(human.next().await.command, Command::Receipt);
    for tick in 0..3 {
        human.send_raw(&format!("SEND\ndestination:/app/lockstep/{id}/input\n\n{{\"tick\":{tick},\"commands\":[]}}\0")).await;
        let message = human.next().await;
        assert_eq!(message.command, Command::Message);
        let frame: serde_json::Value = serde_json::from_slice(&message.body).unwrap();
        assert_eq!(frame["tick"], tick);
        assert_eq!(frame["inputs"], serde_json::json!([[], []]));
    }
    app.stop();
}

#[tokio::test]
async fn lockstep_battle_creation_requires_server_and_database_and_valid_participants() {
    let app = start_app(AppHooks::default(), &[]).await;
    let http = reqwest::Client::new();
    let url = format!("{}/api/server/lockstep-battles", app.base_url());
    let valid = serde_json::json!({"attemptId":"attempt-1","sessionId":"session-1","participants":[11,22],"simulationVersion":"lockstep-v1","sessionType":"PVP"});
    assert_eq!(
        http.post(&url)
            .bearer_auth(player_token(11))
            .json(&valid)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        http.post(&url)
            .bearer_auth(support::server_token())
            .json(&valid)
            .send()
            .await
            .unwrap()
            .status(),
        503
    );
    for participants in [[11, 11], [-2, -1], [0, 22]] {
        let mut invalid = valid.clone();
        invalid["participants"] = serde_json::json!(participants);
        assert_eq!(
            http.post(&url)
                .bearer_auth(support::server_token())
                .json(&invalid)
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
    }
    let mut unsupported = valid.clone();
    unsupported["simulationVersion"] = serde_json::json!("future-version");
    assert_eq!(
        http.post(&url)
            .bearer_auth(support::server_token())
            .json(&unsupported)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    let mut injected = valid;
    injected["initialState"] = serde_json::json!({"randomSeed":1});
    assert!(
        http.post(&url)
            .bearer_auth(support::server_token())
            .json(&injected)
            .send()
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
}

#[tokio::test]
async fn lockstep_authenticates_orders_and_replays_confirmed_input_over_websocket() {
    let app = start_app(AppHooks::default(), &[]).await;
    let http = reqwest::Client::new();
    let request = serde_json::json!({"participants":[11,22],"simulationVersion":"lockstep-v1","initialState":{"seed":42}});
    let create_url = format!("{}/api/server/lockstep-sessions", app.base_url());
    assert_eq!(
        http.post(&create_url)
            .bearer_auth(player_token(11))
            .json(&request)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let created: serde_json::Value = http
        .post(&create_url)
        .bearer_auth(support::server_token())
        .json(&request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = created["sessionId"].as_str().unwrap();
    let initial_url = format!("{}/api/lockstep/{id}", app.base_url());
    assert!(
        http.get(&initial_url)
            .bearer_auth(player_token(33))
            .send()
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
    let initial: serde_json::Value = http
        .get(&initial_url)
        .bearer_auth(player_token(11))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(initial["initialStateJson"], "{\"seed\":42}");

    let mut left = Client::open(&app, &player_token(11)).await;
    let mut right = Client::open(&app, &player_token(22)).await;
    let mut outsider = Client::open(&app, &player_token(33)).await;
    assert_eq!(
        left.connect(&player_token(11)).await.command,
        Command::Connected
    );
    assert_eq!(
        right.connect(&player_token(22)).await.command,
        Command::Connected
    );
    outsider.connect(&player_token(33)).await;
    outsider
        .send_raw(&format!(
            "SUBSCRIBE\nid:o\ndestination:/game/lockstep/{id}\n\n\0"
        ))
        .await;
    assert_eq!(outsider.next().await.command, Command::Error);
    outsider
        .send_raw("SUBSCRIBE\nid:o\ndestination:/game/**\n\n\0")
        .await;
    assert_eq!(outsider.next().await.command, Command::Error);
    outsider
        .send_raw(&format!(
            "SEND\ndestination:/app/lockstep/{id}/input\n\n{{\"tick\":0,\"commands\":[]}}\0"
        ))
        .await;
    assert_eq!(outsider.next().await.command, Command::Error);
    for client in [&mut left, &mut right] {
        client
            .send_raw(&format!(
                "SUBSCRIBE\nid:l\nreceipt:sub\ndestination:/game/lockstep/{id}\n\n\0"
            ))
            .await;
        assert_eq!(client.next().await.command, Command::Receipt);
    }
    for tick in 0..130 {
        let commands = if tick == 0 {
            serde_json::json!([
                {"kind":"selectCard","magicId":7,"xRaw":0,"zRaw":0},
                {"kind":"unselectCard","magicId":7,"xRaw":0,"zRaw":0},
                {"kind":"cast","magicId":7,"xRaw":1,"zRaw":2}
            ])
        } else {
            serde_json::json!([])
        };
        let body = serde_json::json!({"tick":tick,"commands":commands}).to_string();
        let input = format!("SEND\ndestination:/app/lockstep/{id}/input\n\n{body}\0");
        right.send_raw(&input).await;
        left.send_raw(&input).await;
        let l = left.next().await;
        let r = right.next().await;
        assert_eq!(l.command, Command::Message);
        assert_eq!(l.body, r.body);
        let confirmed: serde_json::Value = serde_json::from_slice(&l.body).unwrap();
        assert_eq!(confirmed["tick"], tick);
        assert_eq!(confirmed["sessionId"], id);
        assert_eq!(confirmed["inputs"][0], commands);
        assert_eq!(confirmed["inputs"][1], commands);
    }
    let history_url = format!("{initial_url}/frames?from=0");
    let first: serde_json::Value = http
        .get(history_url)
        .bearer_auth(player_token(11))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(first["nextTick"], 128);
    assert_eq!(first["frames"].as_array().unwrap().len(), 128);
    assert_eq!(first["frames"][0]["inputs"][0][0]["kind"], "selectCard");
    assert_eq!(first["frames"][0]["inputs"][0][1]["kind"], "unselectCard");
    let last: serde_json::Value = http
        .get(format!("{initial_url}/frames?from=128"))
        .bearer_auth(player_token(11))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(last["nextTick"], 130);
    assert_eq!(last["frames"][0]["tick"], 128);
    app.stop();
}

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
