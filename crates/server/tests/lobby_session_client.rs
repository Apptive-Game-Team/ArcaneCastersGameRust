//! Port of `LobbySessionClientTest` against a fake lobby on an ephemeral port.

use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_game_server::lobby::client::lobby_session_client::LobbySessionClient;
use ac_game_server::lobby::config::lobby_properties::LobbyProperties;
use ac_game_server::server::service::server_instance_id_provider::ServerInstanceIdProvider;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::routing::any;

const REQUEST_TIMEOUT: Duration = Duration::from_millis(300);
const MAX_ATTEMPTS: i64 = 2;

#[derive(Debug, Clone)]
struct RecordedRequest {
    path: String,
    authorization: Option<String>,
    content_type: Option<String>,
    body: String,
}

#[derive(Default)]
struct FakeLobby {
    received: Mutex<Vec<RecordedRequest>>,
    status: AtomicU16,
    delay_millis: AtomicU64,
}

async fn handle(
    State(lobby): State<Arc<FakeLobby>>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    lobby.received.lock().unwrap().push(RecordedRequest {
        path: uri.path().to_string(),
        authorization: header("authorization"),
        content_type: header("content-type"),
        body: String::from_utf8_lossy(&body).to_string(),
    });
    let delay = lobby.delay_millis.load(Ordering::Relaxed);
    if delay > 0 {
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    StatusCode::from_u16(lobby.status.load(Ordering::Relaxed)).unwrap()
}

async fn start_fake_lobby() -> (Arc<FakeLobby>, String) {
    let lobby = Arc::new(FakeLobby::default());
    lobby.status.store(200, Ordering::Relaxed);
    let router = Router::new()
        .fallback(any(handle))
        .with_state(lobby.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (lobby, format!("http://{address}"))
}

fn client(
    base_url: Option<&str>,
    token_path: Option<&str>,
) -> (LobbySessionClient, Arc<ServerInstanceIdProvider>) {
    let properties = LobbyProperties::new(
        base_url.map(str::to_string),
        token_path.map(str::to_string),
        Some(REQUEST_TIMEOUT),
        Some(MAX_ATTEMPTS),
    );
    let instance_id = Arc::new(ServerInstanceIdProvider::default());
    (
        LobbySessionClient::new(properties, instance_id.clone()),
        instance_id,
    )
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ac-game-lobby-test-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn posts_session_id_and_instance_id_with_bearer_token() {
    let (lobby, base_url) = start_fake_lobby().await;
    let token_file = temp_dir("token").join("lobby.token");
    std::fs::write(&token_file, "service-token-value\n").unwrap();

    let (client, instance_id) = client(Some(&base_url), token_file.to_str());
    client.notify_session_ended("session-1").await;

    let received = lobby.received.lock().unwrap().clone();
    assert_eq!(received.len(), 1);
    let request = &received[0];
    assert_eq!(request.path, "/api/internal/game-sessions/session-1/ended");
    assert_eq!(
        request.authorization.as_deref(),
        Some("Bearer service-token-value")
    );
    assert!(
        request
            .content_type
            .as_deref()
            .unwrap()
            .contains("application/json")
    );
    assert_eq!(
        request.body,
        format!("{{\"instanceId\":\"{}\"}}", instance_id.get_instance_id())
    );
}

#[tokio::test]
async fn notifies_without_authorization_when_token_path_is_unset() {
    let (lobby, base_url) = start_fake_lobby().await;
    client(Some(&base_url), None)
        .0
        .notify_session_ended("session-1")
        .await;
    let received = lobby.received.lock().unwrap().clone();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].authorization, None);
}

#[tokio::test]
async fn notifies_without_authorization_when_token_file_is_missing() {
    let (lobby, base_url) = start_fake_lobby().await;
    let missing = temp_dir("missing").join("absent.token");
    client(Some(&base_url), missing.to_str())
        .0
        .notify_session_ended("session-1")
        .await;
    let received = lobby.received.lock().unwrap().clone();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].authorization, None);
}

#[tokio::test]
async fn does_not_hang_when_lobby_does_not_respond_in_time() {
    let (lobby, base_url) = start_fake_lobby().await;
    lobby
        .delay_millis
        .store(REQUEST_TIMEOUT.as_millis() as u64 * 5, Ordering::Relaxed);
    let started_at = Instant::now();
    client(Some(&base_url), None)
        .0
        .notify_session_ended("session-1")
        .await;
    // Bounded by the configured timeout per attempt, generously padded for CI scheduling.
    assert!(started_at.elapsed() < REQUEST_TIMEOUT * (MAX_ATTEMPTS as u32 * 4));
}

#[tokio::test]
async fn retries_server_errors_up_to_the_configured_limit() {
    let (lobby, base_url) = start_fake_lobby().await;
    lobby.status.store(503, Ordering::Relaxed);
    client(Some(&base_url), None)
        .0
        .notify_session_ended("session-1")
        .await;
    assert_eq!(lobby.received.lock().unwrap().len(), MAX_ATTEMPTS as usize);
}

#[tokio::test]
async fn does_not_retry_when_the_lobby_rejects_the_request() {
    let (lobby, base_url) = start_fake_lobby().await;
    lobby.status.store(401, Ordering::Relaxed);
    client(Some(&base_url), None)
        .0
        .notify_session_ended("session-1")
        .await;
    assert_eq!(lobby.received.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn skips_notification_when_base_url_is_unset() {
    let (lobby, _) = start_fake_lobby().await;
    client(None, None).0.notify_session_ended("session-1").await;
    client(Some(""), None)
        .0
        .notify_session_ended("session-1")
        .await;
    assert!(lobby.received.lock().unwrap().is_empty());
}
