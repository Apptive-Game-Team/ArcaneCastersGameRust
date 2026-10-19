//! The smoke test driver for a running `ac-game` against a real Postgres. `tools/smoke/run.sh`
//! starts everything and calls the two subcommands:
//!
//! - `ac-smoke fakes <jwks-port> <lobby-port>` serves the account server's JSON Web Key Set (the
//!   test key of `crates/server/tests/fixtures`) and a lobby that answers 200 to everything and
//!   remembers the paths it was called on (`GET /__calls`).
//! - `ac-smoke play <game-url> <lobby-url> <left-uid> <right-uid> <pve-scenario-id>` creates a
//!   PVP session for two players and a PVE session for the first, connects STOMP clients, waits
//!   for each result and for the lobby's `ended` notification, and prints what it saw.
//! - `ac-smoke token` prints a service token, for calling the server by hand.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_protocol::stomp::{Command, Decoded, Frame, StompDecoder};
use anyhow::{Context, bail, ensure};
use axum::Router;
use axum::extract::State;
use axum::http::Uri;
use axum::routing::{any, get};
use futures_util::{SinkExt, StreamExt};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

const JWKS: &str = include_str!("../../../crates/server/tests/fixtures/jwks.json");
const PRIVATE_KEY: &str = include_str!("../../../crates/server/tests/fixtures/jwt-test-key.pem");
const KEY_ID: &str = "test-key-1";
const RESULT_TIMEOUT: Duration = Duration::from_secs(120);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("fakes") if args.len() == 3 => fakes(args[1].parse()?, args[2].parse()?).await,
        Some("play") if args.len() == 6 => {
            play(
                &args[1],
                &args[2],
                args[3].parse()?,
                args[4].parse()?,
                args[5].parse()?,
            )
            .await
        }
        Some("token") => {
            println!("{}", server_token()?);
            Ok(())
        }
        _ => bail!(
            "usage: ac-smoke fakes <jwks-port> <lobby-port> | \
             ac-smoke play <game-url> <lobby-url> <left-uid> <right-uid> <pve-scenario-id> | \
             ac-smoke token"
        ),
    }
}

fn mint(claims: Value) -> anyhow::Result<String> {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(KEY_ID.to_string());
    let key = EncodingKey::from_rsa_pem(PRIVATE_KEY.as_bytes())?;
    Ok(jsonwebtoken::encode(&header, &claims, &key)?)
}

fn expiry() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|now| now.as_secs())
        .unwrap_or_default()
        + 3600
}

fn server_token() -> anyhow::Result<String> {
    mint(json!({"scope": "WORDONLINE_SERVER", "exp": expiry()}))
}

fn player_token(member_id: i64) -> anyhow::Result<String> {
    mint(json!({"scope": "ROLE_USER", "memberId": member_id, "exp": expiry()}))
}

type Calls = Arc<Mutex<Vec<String>>>;

async fn fakes(jwks_port: u16, lobby_port: u16) -> anyhow::Result<()> {
    let jwks = Router::new().route(
        "/.well-known/jwks",
        get(|| async { ([("content-type", "application/json")], JWKS) }),
    );
    let calls: Calls = Arc::default();
    let lobby = Router::new()
        .route(
            "/__calls",
            get(|State(calls): State<Calls>| async move {
                let calls = calls.lock().map(|c| c.clone()).unwrap_or_default();
                axum::Json(calls)
            }),
        )
        .fallback(any(|State(calls): State<Calls>, uri: Uri| async move {
            println!("[fake lobby] {}", uri.path());
            if let Ok(mut calls) = calls.lock() {
                calls.push(uri.path().to_string());
            }
            "{}"
        }))
        .with_state(calls);
    let jwks_listener = TcpListener::bind(("127.0.0.1", jwks_port)).await?;
    let lobby_listener = TcpListener::bind(("127.0.0.1", lobby_port)).await?;
    println!("[fakes] jwks on {jwks_port}, lobby on {lobby_port}");
    let (jwks_result, lobby_result) = tokio::join!(
        axum::serve(jwks_listener, jwks).into_future(),
        axum::serve(lobby_listener, lobby).into_future()
    );
    jwks_result?;
    lobby_result?;
    Ok(())
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Client {
    socket: Socket,
    decoder: StompDecoder,
    pending: Vec<Frame>,
}

impl Client {
    async fn connect(game: SocketAddr, user_id: i64) -> anyhow::Result<Client> {
        let token = player_token(user_id)?;
        let (socket, _) = connect_async(format!("ws://{game}/ws?token={token}"))
            .await
            .context("opening the WebSocket")?;
        let mut client = Client {
            socket,
            decoder: StompDecoder::default(),
            pending: Vec::new(),
        };
        client
            .send_raw(&format!(
                "CONNECT\naccept-version:1.2\nAuthorization:Bearer {token}\n\n\0"
            ))
            .await?;
        let connected = client.next(Duration::from_secs(10)).await?;
        ensure!(
            connected.command == Command::Connected,
            "expected CONNECTED, got {:?}",
            connected.command
        );
        Ok(client)
    }

    async fn send_raw(&mut self, text: &str) -> anyhow::Result<()> {
        self.socket.send(Message::Text(text.into())).await?;
        Ok(())
    }

    async fn subscribe(&mut self, destination: &str) -> anyhow::Result<()> {
        self.send_raw(&format!(
            "SUBSCRIBE\ndestination:{destination}\nid:frames\n\n\0"
        ))
        .await
    }

    async fn send_input(
        &mut self,
        session_id: &str,
        user_id: i64,
        body: &Value,
    ) -> anyhow::Result<()> {
        self.send_raw(&format!(
            "SEND\ndestination:/app/game/input/{session_id}/{user_id}\ncontent-type:application/json\n\n{body}\0"
        ))
        .await
    }

    async fn next(&mut self, timeout: Duration) -> anyhow::Result<Frame> {
        tokio::time::timeout(timeout, async {
            loop {
                if !self.pending.is_empty() {
                    return Ok(self.pending.remove(0));
                }
                let message = self.socket.next().await.context("the WebSocket closed")??;
                let data = match message {
                    Message::Text(text) => text.as_bytes().to_vec(),
                    Message::Binary(bytes) => bytes.to_vec(),
                    _ => continue,
                };
                for item in self.decoder.feed(&data)? {
                    if let Decoded::Frame(frame) = item {
                        self.pending.push(frame);
                    }
                }
            }
        })
        .await
        .context("no frame in time")?
    }

    /// Reads messages until a `result` arrives, pinging every second like the client does so
    /// the server never hands the player to a bot, and casting the first card in hand every two
    /// seconds at `target`.
    async fn until_result(
        &mut self,
        session_id: &str,
        user_id: i64,
        target: Value,
    ) -> anyhow::Result<PlayLog> {
        let deadline = tokio::time::Instant::now() + RESULT_TIMEOUT;
        let mut last_ping = tokio::time::Instant::now() - Duration::from_secs(2);
        let mut last_cast = tokio::time::Instant::now();
        let mut hand: Vec<i64> = Vec::new();
        let mut request_id = 0;
        let mut log = PlayLog::default();
        loop {
            let now = tokio::time::Instant::now();
            ensure!(now < deadline, "no result within {RESULT_TIMEOUT:?}");
            if now - last_ping >= Duration::from_secs(1) {
                self.send_input(session_id, user_id, &json!({"type": "ping"}))
                    .await?;
                last_ping = now;
            }
            if now - last_cast >= Duration::from_secs(2) && !hand.is_empty() {
                let magic_id = hand.remove(0);
                request_id += 1;
                self.send_input(
                    session_id,
                    user_id,
                    &json!({"type": "useMagic", "magicId": magic_id, "id": request_id,
                            "position": target}),
                )
                .await?;
                last_cast = now;
            }
            let frame = match self.next(Duration::from_secs(1)).await {
                Ok(frame) => frame,
                Err(_) => continue,
            };
            if frame.command == Command::Error {
                bail!("STOMP ERROR: {}", String::from_utf8_lossy(&frame.body));
            }
            if frame.command != Command::Message {
                continue;
            }
            let payload: Value = serde_json::from_slice(&frame.body)?;
            if std::env::var_os("SMOKE_DUMP").is_some() {
                eprintln!("[dump {user_id}] {}", String::from_utf8_lossy(&frame.body));
            }
            match payload["type"].as_str() {
                Some("result") => {
                    log.result = payload;
                    return Ok(log);
                }
                Some("frame") => {
                    log.frames += 1;
                    if let Some(added) = payload["cards"]["added"].as_array() {
                        hand.extend(added.iter().filter_map(Value::as_i64));
                    }
                }
                // The snapshot carries the whole hand, including what was dealt before the
                // subscription.
                Some("sync") => {
                    log.frames += 1;
                    if let Some(cards) = payload["snapshotResponseDto"]["myCards"].as_array() {
                        hand = cards.iter().filter_map(Value::as_i64).collect();
                    }
                }
                Some("magicValid") => {
                    if payload["valid"] == true {
                        log.valid_casts += 1;
                    } else {
                        log.rejected_casts.push(payload["resultCode"].to_string());
                    }
                }
                _ => {}
            }
        }
    }
}

#[derive(Debug, Default)]
struct PlayLog {
    result: Value,
    frames: usize,
    valid_casts: usize,
    rejected_casts: Vec<String>,
}

impl std::fmt::Display for PlayLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} frames, {} valid casts, rejected {:?}, result {}",
            self.frames, self.valid_casts, self.rejected_casts, self.result
        )
    }
}

async fn create_session(
    http: &reqwest::Client,
    game_url: &str,
    body: Value,
) -> anyhow::Result<Value> {
    let response = http
        .post(format!("{game_url}/api/server/game-sessions"))
        .bearer_auth(server_token()?)
        .json(&body)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    ensure!(
        status.is_success(),
        "session creation answered {status}: {text}"
    );
    let ready: Value = serde_json::from_str(&text)?;
    ensure!(ready["ready"] == true, "session not ready: {ready}");
    Ok(ready)
}

async fn wait_for_lobby_call(
    http: &reqwest::Client,
    lobby_url: &str,
    path: &str,
) -> anyhow::Result<()> {
    for _ in 0..200 {
        let calls: Vec<String> = http
            .get(format!("{lobby_url}/__calls"))
            .send()
            .await?
            .json()
            .await?;
        if calls.iter().any(|call| call == path) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("the lobby never heard {path}")
}

fn socket_address(game_url: &str) -> anyhow::Result<SocketAddr> {
    let host = game_url.trim_start_matches("http://").trim_end_matches('/');
    host.parse()
        .with_context(|| format!("game url must be http://<ip>:<port>, got {game_url}"))
}

async fn play(
    game_url: &str,
    lobby_url: &str,
    left: i64,
    right: i64,
    scenario_id: i64,
) -> anyhow::Result<()> {
    let http = reqwest::Client::new();
    let game = socket_address(game_url)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|now| now.as_millis())
        .unwrap_or_default();

    // PVP: both players connect and play until the clock runs out.
    let pvp_id = format!("smoke-pvp-{stamp}");
    let ready = create_session(
        &http,
        game_url,
        json!({"attemptId": format!("{pvp_id}-a"), "sessionId": pvp_id, "uid1": left,
               "uid2": right, "sessionType": "PVP"}),
    )
    .await?;
    println!("[pvp] created: {ready}");
    let mut left_client = Client::connect(game, left).await?;
    let mut right_client = Client::connect(game, right).await?;
    left_client
        .subscribe(&format!("/game/{pvp_id}/frameInfos/{left}"))
        .await?;
    right_client
        .subscribe(&format!("/game/{pvp_id}/frameInfos/{right}"))
        .await?;
    let (left_log, right_log) = tokio::join!(
        left_client.until_result(&pvp_id, left, json!({"x": 8, "y": 0, "z": 5})),
        right_client.until_result(&pvp_id, right, json!({"x": 10, "y": 0, "z": 5}))
    );
    let (left_log, right_log) = (left_log?, right_log?);
    println!("[pvp] left: {left_log}");
    println!("[pvp] right: {right_log}");
    ensure!(left_log.frames > 0 && right_log.frames > 0, "no frames");
    wait_for_lobby_call(
        &http,
        lobby_url,
        &format!("/api/internal/game-sessions/{pvp_id}/ended"),
    )
    .await?;
    println!("[pvp] lobby notified");

    // PVE: one player against the scenario until it is decided.
    let pve_id = format!("smoke-pve-{stamp}");
    let ready = create_session(
        &http,
        game_url,
        json!({"attemptId": format!("{pve_id}-a"), "sessionId": pve_id, "uid1": left,
               "sessionType": "PVE", "scenarioId": scenario_id}),
    )
    .await?;
    println!("[pve] created: {ready}");
    let mut pve_client = Client::connect(game, left).await?;
    pve_client
        .subscribe(&format!("/game/{pve_id}/frameInfos/{left}"))
        .await?;
    let pve_log = pve_client
        .until_result(&pve_id, left, json!({"x": 8, "y": 0, "z": 5}))
        .await?;
    println!("[pve] {pve_log}");
    wait_for_lobby_call(
        &http,
        lobby_url,
        &format!("/api/internal/game-sessions/{pve_id}/ended"),
    )
    .await?;
    println!("[pve] lobby notified");
    println!("SESSIONS {pvp_id} {pve_id}");
    Ok(())
}
