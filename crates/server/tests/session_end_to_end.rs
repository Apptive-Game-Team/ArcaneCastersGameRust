//! One PVP match end to end: the lobby creates the session over HTTP, two players connect over
//! STOMP, one casts, both receive frames, the match runs out of time, both get the result and the
//! lobby hears that the session ended. Every data source is in memory; the lobby is a fake HTTP
//! server.

mod support;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_game_server::app_state::{AppHooks, AppState};
use ac_game_server::config::AppConfig;
use ac_game_server::config::property_source::PropertySource;
use ac_game_server::game_server::GameServer;
use ac_game_server::router::app_router;
use ac_protocol::stomp::{Command, Decoded, Frame, StompDecoder};
use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::routing::any;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use support::fakes::{
    CountingCache, FakeGameStore, RecordingLobby, data_sources, match_parameters,
};
use support::{player_token, server_token, start_jwks_server};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start_message(client: &mut Client, phase: &str) -> Value {
    loop {
        let frame = client.next().await;
        if frame.command == Command::Message {
            let value: Value = serde_json::from_slice(&frame.body).unwrap();
            if value["type"] == "sessionStart" && value["phase"] == phase {
                return value;
            }
        }
    }
}

async fn send_start(client: &mut Client, user: i64, kind: &str, message: &Value) {
    let payload =
        json!({"type":kind,"epoch":message["epoch"],"snapshotToken":message["snapshotToken"]});
    client.send_raw(&format!("SEND\ndestination:/app/game/start/prepared-e2e/{user}\ncontent-type:application/json\n\n{payload}\0")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn both_authenticated_clients_must_subscribe_load_and_apply_before_combat() {
    let (_, lobby_url) = start_fake_lobby().await;
    let server = start_server(&lobby_url).await;
    let http = reqwest::Client::new();
    let support: Value = http
        .get(format!(
            "http://{}/api/server/game-sessions/start-protocol",
            server.address
        ))
        .bearer_auth(server_token())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(support["startProtocolVersion"], 1);
    let created: Value = http
        .post(format!(
            "http://{}/api/server/game-sessions",
            server.address
        ))
        .bearer_auth(server_token())
        .json(
            &json!({"attemptId":"prepare-e2e","sessionId":"prepared-e2e",
            "uid1":1,"uid2":2,"sessionType":"PVP","startProtocolVersion":1}),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(created["ready"], true);
    assert_eq!(created["startProtocolVersion"], 1);
    let mut left = Client::connect(server.address, 1).await;
    left.send_raw("SUBSCRIBE\ndestination:/game/prepared-e2e/start/1\nid:start\n\n\0")
        .await;
    let waiting = start_message(&mut left, "waiting").await;
    send_start(&mut left, 1, "connectionReady", &waiting).await;
    // 테스트 경기의 총 길이(1.5초)보다 오래 기다려도 전투는 시작되지 않는다.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let entry = server
        .game_server
        .session_service
        .get_session_entry("prepared-e2e")
        .unwrap();
    assert_eq!(entry.handle.get_frame_num(), 0);
    assert!(server.store.record_ends().is_empty());
    let mut right = Client::connect(server.address, 2).await;
    right
        .send_raw("SUBSCRIBE\ndestination:/game/prepared-e2e/start/2\nid:start\n\n\0")
        .await;
    let waiting = start_message(&mut right, "waiting").await;
    send_start(&mut right, 2, "connectionReady", &waiting).await;
    let loading_left = start_message(&mut left, "loadGame").await;
    let loading_right = start_message(&mut right, "loadGame").await;
    left.subscribe("/game/prepared-e2e/frameInfos/1").await;
    right.subscribe("/game/prepared-e2e/frameInfos/2").await;
    send_start(&mut left, 1, "sceneReady", &loading_left).await;
    send_start(&mut right, 2, "sceneReady", &loading_right).await;
    let snapshot_left = start_message(&mut left, "snapshot").await;
    let snapshot_right = start_message(&mut right, "snapshot").await;
    assert_eq!(snapshot_left["snapshot"]["snapshotResponseDto"]["frame"], 0);
    send_start(&mut left, 1, "startReady", &snapshot_left).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!entry.start_gate.as_ref().unwrap().is_running());
    send_start(&mut right, 2, "startReady", &snapshot_right).await;
    start_message(&mut left, "running").await;
    start_message(&mut right, "running").await;
    let (sync, _) = left.until_type("sync").await;
    assert!(sync["remainingTime"].as_i64().unwrap() >= 1);
    assert!(entry.start_gate.as_ref().unwrap().is_running());
    entry.handle.close();
}

struct Client {
    socket: Socket,
    decoder: StompDecoder,
    pending: Vec<Frame>,
}

impl Client {
    async fn connect(address: SocketAddr, user_id: i64) -> Client {
        let token = player_token(user_id);
        let (socket, _) = connect_async(format!("ws://{address}/ws?token={token}"))
            .await
            .unwrap();
        let mut client = Client {
            socket,
            decoder: StompDecoder::default(),
            pending: Vec::new(),
        };
        client
            .send_raw(&format!(
                "CONNECT\naccept-version:1.2\nAuthorization:Bearer {token}\n\n\0"
            ))
            .await;
        assert_eq!(client.next().await.command, Command::Connected);
        client
    }

    async fn send_raw(&mut self, text: &str) {
        self.socket.send(Message::Text(text.into())).await.unwrap();
    }

    async fn subscribe(&mut self, destination: &str) {
        self.send_raw(&format!(
            "SUBSCRIBE\ndestination:{destination}\nid:frames\n\n\0"
        ))
        .await;
    }

    async fn send_input(&mut self, session_id: &str, user_id: i64, body: &Value) {
        self.send_raw(&format!(
            "SEND\ndestination:/app/game/input/{session_id}/{user_id}\ncontent-type:application/json\n\n{body}\0"
        ))
        .await;
    }

    async fn next(&mut self) -> Frame {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if !self.pending.is_empty() {
                    return self.pending.remove(0);
                }
                let message = self.socket.next().await.unwrap().unwrap();
                let data = match message {
                    Message::Text(text) => text.as_bytes().to_vec(),
                    Message::Binary(bytes) => bytes.to_vec(),
                    _ => continue,
                };
                for item in self.decoder.feed(&data).unwrap() {
                    if let Decoded::Frame(frame) = item {
                        self.pending.push(frame);
                    }
                }
            }
        })
        .await
        .expect("no frame within 10 seconds")
    }

    /// Reads messages until one of type `message_type` arrives; returns it and every type seen.
    async fn until_type(&mut self, message_type: &str) -> (Value, Vec<String>) {
        let mut seen = Vec::new();
        loop {
            let frame = self.next().await;
            if frame.command != Command::Message {
                continue;
            }
            let payload: Value = serde_json::from_slice(&frame.body).unwrap();
            let current = payload["type"].as_str().unwrap_or("").to_string();
            seen.push(current.clone());
            if current == message_type {
                return (payload, seen);
            }
        }
    }
}

#[derive(Default)]
struct FakeLobby {
    ended: Mutex<Vec<String>>,
}

async fn lobby_handler(State(lobby): State<Arc<FakeLobby>>, uri: Uri) -> StatusCode {
    lobby.ended.lock().unwrap().push(uri.path().to_string());
    StatusCode::OK
}

async fn start_fake_lobby() -> (Arc<FakeLobby>, String) {
    let lobby = Arc::new(FakeLobby::default());
    let router = Router::new()
        .fallback(any(lobby_handler))
        .with_state(lobby.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (lobby, format!("http://{address}"))
}

struct Server {
    address: SocketAddr,
    game_server: GameServer,
    store: Arc<FakeGameStore>,
    _shutdown: watch::Sender<bool>,
}

async fn start_server(lobby_url: &str) -> Server {
    let account_url = start_jwks_server().await;
    let token_file =
        std::env::temp_dir().join(format!("ac-game-e2e-lobby-{}.token", std::process::id()));
    std::fs::write(&token_file, "service-token\n").unwrap();
    let config = AppConfig::from_source(&PropertySource::from_pairs(&[
        ("ACCOUNT_SERVER_URL", account_url.as_str()),
        ("LOBBY_BASE_URL", lobby_url),
        ("JWT_FILE_PATH", token_file.to_str().unwrap()),
        ("PROTOCOL", "http"),
        ("DOMAIN", "game.test"),
        ("EXTERNAL_PORT", "7777"),
        ("GAME_MAP_SELECTION", "GRASSLAND"),
        ("BOT_AUTO_MATCH_ENABLED", "false"),
        ("BOT_EXECUTOR_POOL_SIZE", "1"),
    ]))
    .unwrap();
    let (shutdown_sender, shutdown) = watch::channel(false);
    let mut state = AppState::new(Arc::new(config), AppHooks::default(), shutdown.clone());

    let store = FakeGameStore::new();
    let lobby_notifier = Arc::new(ac_game_server::store::BlockingLobbyNotifier::new(
        state.lobby_session_client.clone(),
        tokio::runtime::Handle::current(),
    ));
    let mut sources = data_sources(
        store.clone(),
        Arc::new(RecordingLobby::default()),
        // The match clock runs out after 1.5 s.
        match_parameters(1500.0),
        Arc::new(CountingCache::default()),
    );
    sources.lobby = lobby_notifier;
    let game_server = GameServer::build(&state, sources, Arc::new(|| {})).unwrap();
    state.hooks = game_server.hooks();
    game_server.start(shutdown).await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = app_router(state).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    Server {
        address,
        game_server,
        store,
        _shutdown: shutdown_sender,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pvp_match_runs_from_creation_to_the_lobby_notification() {
    let (lobby, lobby_url) = start_fake_lobby().await;
    let server = start_server(&lobby_url).await;
    let http = reqwest::Client::new();

    // The startup sequence published the server and swept leftovers.
    assert!(
        server
            .store
            .calls()
            .starts_with(&["set_server_status ACTIVE".to_string()])
    );
    assert_eq!(
        server
            .store
            .abandon_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );

    let response = http
        .post(format!(
            "http://{}/api/server/game-sessions",
            server.address
        ))
        .bearer_auth(server_token())
        .json(&json!({
            "attemptId": "attempt-1",
            "sessionId": "e2e-1",
            "uid1": 1,
            "uid2": 2,
            "sessionType": "PVP"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let ready: Value = response.json().await.unwrap();
    assert_eq!(ready["ready"], true);
    assert_eq!(ready["sessionId"], "e2e-1");
    assert_eq!(ready["serverUrl"], "http://game.test:7777");
    assert_eq!(ready["webSocketUrl"], "http://game.test:7777/ws");
    assert_eq!(ready["mapType"], "GRASSLAND");
    assert!(ready["instanceId"].is_string());

    let active: Value = http
        .get(format!(
            "http://{}/api/server/game-sessions/e2e-1/active",
            server.address
        ))
        .bearer_auth(server_token())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(active, json!({"value": true}));
    let length: Value = http
        .get(format!(
            "http://{}/api/server/game-sessions/length",
            server.address
        ))
        .bearer_auth(server_token())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(length, json!({"length": 1}));

    let mut left = Client::connect(server.address, 1).await;
    let mut right = Client::connect(server.address, 2).await;
    left.subscribe("/game/e2e-1/frameInfos/1").await;
    right.subscribe("/game/e2e-1/frameInfos/2").await;

    left.send_input("e2e-1", 1, &json!({"type": "ping"})).await;
    left.send_input(
        "e2e-1",
        1,
        &json!({"type": "useMagic", "magicId": 5, "id": 1, "position": {"x": 3, "y": 0, "z": 3}}),
    )
    .await;

    // The cast is answered on the loop thread, to the caster only.
    let (magic_valid, _) = left.until_type("magicValid").await;
    assert_eq!(magic_valid["valid"], false);
    // Both players receive the frame stream and, when the clock runs out, the result.
    let (_, right_seen) = right.until_type("frame").await;
    assert!(!right_seen.is_empty());
    let (left_result, left_seen) = left.until_type("result").await;
    assert!(
        left_seen
            .iter()
            .any(|seen| seen == "frame" || seen == "sync")
    );
    assert_eq!(left_result["leftPlayer"], "Draw");
    let (right_result, _) = right.until_type("result").await;
    assert_eq!(right_result["rightPlayer"], "Draw");

    // The teardown runs on the loop thread and ends with the lobby notification.
    let mut notified = Vec::new();
    for _ in 0..200 {
        notified = lobby.ended.lock().unwrap().clone();
        if !notified.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(notified, ["/api/internal/game-sessions/e2e-1/ended"]);
    assert!(
        !server
            .game_server
            .session_service
            .is_session_active("e2e-1")
    );
    let record_ends = server.store.record_ends();
    assert_eq!(record_ends.len(), 1);
    assert_eq!(
        record_ends[0].status,
        ac_data::statistic::game_result::GameSessionStatus::Draw
    );
    // a timed-out PVP draw is still rated, and both players are back online
    assert_eq!(server.store.match_results.lock().unwrap().len(), 1);
    assert_eq!(*server.store.marked_online.lock().unwrap(), [1, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_is_not_active_refuses_the_session_with_its_identity() {
    let (_lobby, lobby_url) = start_fake_lobby().await;
    let server = start_server(&lobby_url).await;
    server
        .store
        .set_state(ac_data::server::server_repository::ServerState::Draining);

    let response = reqwest::Client::new()
        .post(format!(
            "http://{}/api/server/game-sessions",
            server.address
        ))
        .bearer_auth(server_token())
        .json(&json!({"attemptId": "a", "sessionId": "s", "uid1": 1, "uid2": 2}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["ready"], false);
    assert_eq!(body["mapType"], Value::Null);
    assert!(body["instanceId"].is_string());
    assert!(
        server
            .game_server
            .session_service
            .get_session_entries()
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_bot_personas_and_invalidation_answer_like_java() {
    let (_lobby, lobby_url) = start_fake_lobby().await;
    let server = start_server(&lobby_url).await;
    let http = reqwest::Client::new();
    let admin = support::admin_token(1);

    let created = http
        .post(format!("http://{}/api/admin/bots", server.address))
        .bearer_auth(&admin)
        .json(
            &json!({"userId": -5, "name": "Ember", "tier": "BEGINNER", "thinkingTimeMs": 100,
            "reactionIntervalFrames": 8, "counterAggression": 0.5}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created: Value = created.json().await.unwrap();
    assert_eq!(created["userId"], -5);
    assert_eq!(created["temperament"], "WARM");

    let missing = http
        .get(format!("http://{}/api/admin/bots/-99", server.address))
        .bearer_auth(&admin)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let rejected = http
        .post(format!("http://{}/api/admin/bots", server.address))
        .bearer_auth(&admin)
        .json(&json!({"userId": 5, "name": "Human", "tier": "BEGINNER"}))
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        rejected.text().await.unwrap(),
        "Bot user ID must be negative: 5"
    );

    let deleted = http
        .delete(format!("http://{}/api/admin/bots/-5", server.address))
        .bearer_auth(&admin)
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

    let invalidated = http
        .post(format!("http://{}/api/admin/invalidate", server.address))
        .bearer_auth(server_token())
        .send()
        .await
        .unwrap();
    assert_eq!(invalidated.status(), StatusCode::OK);
}
