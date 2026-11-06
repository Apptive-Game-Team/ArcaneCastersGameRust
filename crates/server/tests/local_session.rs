//! `LocalSessionIntegrationTest`: a local server in this process, loaded from the Java test
//! fixture, playing Practice and PVE matches to the end.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_game_server::local::local_init::LocalInit;
use ac_game_server::local::local_launcher::LocalServer;
use ac_game_server::local::local_protocol::LocalProtocol;
use ac_game_server::local::local_static_data_importer::Cell;
use ac_protocol::stomp::{Command, Decoded, StompDecoder};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const TOKEN: &str = "abababababababababababababababababababababababababababababababab";
const WRONG_TOKEN: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const DECK: [i64; 15] = [7, 7, 7, 8, 8, 8, 19, 19, 19, 1, 1, 1, 25, 25, 25];

#[derive(Clone, Default)]
struct ProtocolOutput(Arc<Mutex<Vec<u8>>>);

impl Write for ProtocolOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl ProtocolOutput {
    /// Only complete lines: the last one may still be half written.
    fn lines(&self) -> Vec<Value> {
        let output = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        let end = output.rfind('\n').map_or(0, |end| end + 1);
        output[..end]
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn index_of(&self, message_type: &str, session_id: &str) -> Option<usize> {
        self.lines()
            .iter()
            .position(|line| line["type"] == message_type && line["sessionId"] == session_id)
    }

    async fn await_line(&self, message_type: &str, session_id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(index) = self.index_of(message_type, session_id) {
                return self.lines()[index].clone();
            }
            assert!(
                Instant::now() < deadline,
                "no {message_type} line for {session_id} within 20 s"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

struct Local {
    server: LocalServer,
    output: ProtocolOutput,
    client: reqwest::Client,
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/local/static.json")
}

async fn start() -> Local {
    let output = ProtocolOutput::default();
    let init = LocalInit {
        token: TOKEN.to_string(),
        data_dir: std::env::temp_dir().join("ac-local-session-test"),
        static_data_path: fixture(),
    };
    let server = LocalServer::start(
        &init,
        Arc::new(LocalProtocol::new(Box::new(output.clone()))),
    )
    .await
    .unwrap();
    // Short matches.
    shorten(&server, 3000.0);
    Local {
        server,
        output,
        client: reqwest::Client::new(),
    }
}

fn shorten(server: &LocalServer, duration_millis: f64) {
    assert_eq!(
        server
            .database
            .set_parameter_value("game", "duration", duration_millis),
        1
    );
    server.database.invalidate_cache();
}

impl Local {
    fn practice_request(&self, session_id: &str, tick_rate: i32) -> Value {
        json!({
            "sessionId": session_id,
            "type": "PRACTICE",
            "scenarioId": null,
            "leftUserId": 5,
            "rightUserId": -17,
            "leftUser": {"id": 5, "name": "player", "email": "player@example.com"},
            "rightUser": {"id": -17, "name": "bot", "email": "bot@theevilent.com"},
            "leftDeckCardIds": DECK,
            "ownedMagicIds": [1, 7, 8, 19, 25],
            "noviceProgress": 0.5,
            "staticVersion": self.server.database.static_version(),
            "issuedAt": "2026-10-12T03:00:00Z",
            "tickRate": tick_rate,
        })
    }

    async fn post(&self, token: Option<&str>, body: &Value) -> reqwest::Response {
        let mut request = self
            .client
            .post(format!(
                "http://127.0.0.1:{}/api/local/sessions",
                self.server.port
            ))
            .json(body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        request.send().await.unwrap()
    }

    fn session_active(&self, session_id: &str) -> bool {
        self.server
            .game_server
            .session_service
            .is_session_active(session_id)
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        for entry in self
            .server
            .game_server
            .session_service
            .get_session_entries()
        {
            entry.handle.close();
        }
        self.server.stop();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn imports_the_fixture_and_reports_its_version() {
    let local = start().await;
    assert_eq!(local.server.database.static_version().len(), 64);
    assert_eq!(
        local
            .server
            .database
            .column_values("bot_personas", "user_id")
            .len(),
        3
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn practice_session_runs_to_the_end_and_prints_its_result() {
    let local = start().await;
    let response = local
        .post(Some(TOKEN), &local.practice_request("local-practice-1", 30))
        .await;

    assert_eq!(response.status(), 201);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["sessionId"], "local-practice-1");
    assert_eq!(
        body["webSocketUrl"],
        format!("ws://127.0.0.1:{}/ws", local.server.port)
    );

    let users = local.server.database.column_values("users", "id");
    let progress = local
        .server
        .database
        .column_values("users", "novice_progress");
    let player = users
        .iter()
        .position(|id| *id == Cell::Int(5))
        .expect("the player row");
    assert_eq!(progress[player], Cell::Float(0.5));
    let owners = local
        .server
        .database
        .column_values("user_magics", "user_id");
    let counts = local.server.database.column_values("user_magics", "count");
    assert_eq!(
        owners
            .iter()
            .zip(&counts)
            .filter(|(owner, count)| **owner == Cell::Int(5) && **count == Cell::Int(3))
            .count(),
        5
    );

    let result = local
        .output
        .await_line("matchResult", "local-practice-1")
        .await;
    let outcome = result["outcome"].as_str().unwrap();
    assert!(outcome == "WIN" || outcome == "DRAW", "{result}");
    assert_eq!(result["tickRate"], 30);
    assert!(result["frameCount"].as_i64().unwrap() > 30, "{result}");
    let duration = result["durationMillis"].as_i64().unwrap();
    assert!((3000..=15000).contains(&duration), "{result}");
    assert!(!result["localServerVersion"].as_str().unwrap().is_empty());
    let deck_users: Vec<i64> = result["decks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|deck| deck["userId"].as_i64().unwrap())
        .collect();
    assert!(
        deck_users.contains(&5) && deck_users.contains(&-17),
        "{result}"
    );
    assert!(result["magics"].is_array());
    if outcome == "WIN" {
        let mut participants = [
            result["winUserId"].as_i64().unwrap(),
            result["lossUserId"].as_i64().unwrap(),
        ];
        participants.sort();
        assert_eq!(participants, [-17, 5]);
    } else {
        assert!(result["winUserId"].is_null() && result["lossUserId"].is_null());
    }

    let stats = local
        .output
        .await_line("matchStats", "local-practice-1")
        .await;
    assert_eq!(stats["targetTickRate"], 30);
    let mean_fps = stats["meanFps"].as_f64().unwrap();
    assert!((20.0..=31.0).contains(&mean_fps), "{stats}");
    assert!(stats["p10Fps"].as_f64().unwrap() > 0.0, "{stats}");
    assert!(
        local.output.index_of("matchStats", "local-practice-1")
            < local.output.index_of("matchResult", "local-practice-1")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn practice_card_hover_pauses_and_resumes_over_stomp() {
    let local = start().await;
    shorten(&local.server, 10_000.0);
    let response = local
        .post(Some(TOKEN), &local.practice_request("hover", 30))
        .await;
    assert_eq!(response.status(), 201);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["supportsCardHoverPause"], true);
    let url = format!("{}?token={TOKEN}", body["webSocketUrl"].as_str().unwrap());
    let (mut socket, _) = connect_async(url).await.unwrap();
    socket
        .send(Message::Text(
            format!("CONNECT\naccept-version:1.2\nAuthorization:Bearer {TOKEN}\n\n\0").into(),
        ))
        .await
        .unwrap();

    let mut decoder = StompDecoder::default();
    assert_eq!(
        next_stomp(&mut socket, &mut decoder).await.command,
        Command::Connected
    );
    socket
        .send(Message::Text(
            "SUBSCRIBE\nid:hover\ndestination:/game/hover/frameInfos/5\n\n\0".into(),
        ))
        .await
        .unwrap();

    let send_hover =
        |hovering| {
            Message::Text(format!(
        "SEND\ndestination:/app/game/input/hover/5\ncontent-type:application/json\n\n{}\0",
        json!({"type": "cardHover", "hovering": hovering}),
    ).into())
        };
    socket.send(send_hover(true)).await.unwrap();
    let paused = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let frame = next_stomp(&mut socket, &mut decoder).await;
            let payload: Value = serde_json::from_slice(&frame.body).unwrap();
            if payload["practicePaused"] == true {
                break payload;
            }
        }
    })
    .await
    .expect("pause confirmation");
    let heartbeat = next_stomp(&mut socket, &mut decoder).await;
    let heartbeat: Value = serde_json::from_slice(&heartbeat.body).unwrap();
    assert_eq!(heartbeat["type"], "sync");
    assert_eq!(heartbeat["practicePaused"], true);
    assert_eq!(heartbeat["remainingTime"], paused["remainingTime"]);
    assert_eq!(heartbeat["updatedMana"], paused["updatedMana"]);

    socket.send(send_hover(false)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let frame = next_stomp(&mut socket, &mut decoder).await;
            let payload: Value = serde_json::from_slice(&frame.body).unwrap();
            if payload["practicePaused"] != true {
                assert!(matches!(payload["type"].as_str(), Some("frame" | "sync")));
                break;
            }
        }
    })
    .await
    .expect("resume confirmation");
}

async fn next_stomp(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    decoder: &mut StompDecoder,
) -> ac_protocol::stomp::Frame {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let data = socket.next().await.unwrap().unwrap().into_data();
            if let Some(frame) =
                decoder
                    .feed(&data)
                    .unwrap()
                    .into_iter()
                    .find_map(|item| match item {
                        Decoded::Frame(frame) => Some(frame),
                        _ => None,
                    })
            {
                return frame;
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn pve_session_runs_its_scenario_to_the_end() {
    let local = start().await;
    // A two second Survive scenario next to the fixture's real ones.
    let database = &local.server.database;
    database
        .insert("scenarios", &[("id", json!(9001)), ("stage_id", json!(1))])
        .unwrap();
    database
        .insert(
            "pve_scenario_installers",
            &[
                ("id", json!(90001)),
                ("installer_id", json!("nest")),
                ("prefab_type", json!("PveNatureSlimeNest")),
                ("master", json!("RightPlayer")),
                ("position_x", json!(14)),
                ("position_y", json!(0)),
                ("position_z", json!(5)),
                ("sort_order", json!(1)),
                ("scenario_id", json!(9001)),
                ("max_hp", json!(800)),
            ],
        )
        .unwrap();
    database
        .insert(
            "pve_scenario_rules",
            &[
                ("scenario_id", json!(9001)),
                ("win_condition", json!("Survive")),
                ("survive_seconds", json!(2)),
            ],
        )
        .unwrap();

    let mut request = local.practice_request("local-pve-1", 20);
    request["type"] = json!("PVE");
    request["scenarioId"] = json!(9001);
    request["rightUserId"] = json!(-1);
    let response = local.post(Some(TOKEN), &request).await;
    assert_eq!(response.status(), 201, "{}", response.text().await.unwrap());

    let result = local.output.await_line("matchResult", "local-pve-1").await;
    assert_eq!(result["outcome"], "WIN", "{result}");
    assert_eq!(result["winUserId"], 5);
    assert_eq!(result["lossUserId"], -1);
    assert_eq!(result["tickRate"], 20);
    let stats = local.output.await_line("matchStats", "local-pve-1").await;
    assert_eq!(stats["targetTickRate"], 20);
}

#[tokio::test(flavor = "multi_thread")]
async fn new_session_abandons_the_running_one() {
    let local = start().await;
    shorten(&local.server, 600_000.0);

    let first = local.practice_request("local-first", 20);
    assert_eq!(local.post(Some(TOKEN), &first).await.status(), 201);
    // The same request again is a retry, not a new session.
    assert_eq!(local.post(Some(TOKEN), &first).await.status(), 201);
    assert!(local.session_active("local-first"));

    let second = local.practice_request("local-second", 20);
    assert_eq!(local.post(Some(TOKEN), &second).await.status(), 201);

    let result = local.output.await_line("matchResult", "local-first").await;
    assert_eq!(result["outcome"], "ABANDONED", "{result}");
    assert!(result["winUserId"].is_null());
    assert!(local.session_active("local-second"));
}

#[tokio::test(flavor = "multi_thread")]
async fn rejects_any_other_token() {
    let local = start().await;
    let request = local.practice_request("local-rejected", 20);
    assert!(
        local
            .post(Some(WRONG_TOKEN), &request)
            .await
            .status()
            .is_client_error()
    );
    assert!(local.post(None, &request).await.status().is_client_error());
    assert!(
        local
            .server
            .game_server
            .session_service
            .get_session_object("local-rejected")
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn rejects_malformed_requests_with_bad_request() {
    let local = start().await;
    let mut request = local.practice_request("local-bad", 20);
    request["type"] = json!("PVP");
    assert_eq!(local.post(Some(TOKEN), &request).await.status(), 400);

    let mut unknown_magic = local.practice_request("local-bad", 20);
    unknown_magic["leftDeckCardIds"] = json!([999_999]);
    assert_eq!(local.post(Some(TOKEN), &unknown_magic).await.status(), 400);
}

/// Whether CONNECT through `/ws?token=<query_token>` with `Authorization: Bearer
/// <header_token>` is answered with CONNECTED; `None` when the handshake itself is refused.
async fn stomp_connect(port: u16, query_token: &str, header_token: &str) -> Option<bool> {
    let url = format!("ws://127.0.0.1:{port}/ws?token={query_token}");
    let (mut socket, _) = connect_async(url).await.ok()?;
    socket
        .send(Message::Text(
            format!("CONNECT\naccept-version:1.2\nAuthorization:Bearer {header_token}\n\n\0")
                .into(),
        ))
        .await
        .ok()?;
    let mut decoder = StompDecoder::default();
    let answer = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(message)) = socket.next().await {
            let data = match message {
                Message::Text(text) => text.as_bytes().to_vec(),
                Message::Binary(bytes) => bytes.to_vec(),
                Message::Close(_) => return false,
                _ => continue,
            };
            for item in decoder.feed(&data).unwrap_or_default() {
                if let Decoded::Frame(frame) = item {
                    return frame.command == Command::Connected;
                }
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    Some(answer)
}

#[tokio::test(flavor = "multi_thread")]
async fn web_socket_accepts_only_the_init_token() {
    let local = start().await;
    let port = local.server.port;

    assert_eq!(stomp_connect(port, TOKEN, TOKEN).await, Some(true));
    assert_eq!(stomp_connect(port, WRONG_TOKEN, TOKEN).await, None);
    assert_ne!(stomp_connect(port, TOKEN, WRONG_TOKEN).await, Some(true));
}
