//! Shared helpers: a fake account JSON Web Key Set server, token minting with the fixture key,
//! and an app server on an ephemeral port.

#![allow(dead_code)]

pub mod fakes;
pub mod sessions;

use std::net::SocketAddr;
use std::sync::Arc;

use ac_game_server::app_state::{AppHooks, AppState};
use ac_game_server::config::AppConfig;
use ac_game_server::config::property_source::PropertySource;
use ac_game_server::router::app_router;
use axum::Router;
use axum::routing::get;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;

const JWKS: &str = include_str!("../fixtures/jwks.json");
const PRIVATE_KEY: &str = include_str!("../fixtures/jwt-test-key.pem");

pub async fn start_jwks_server() -> String {
    let router = Router::new().route(
        "/.well-known/jwks",
        get(|| async { ([("content-type", "application/json")], JWKS) }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}")
}

pub fn mint(claims: Value) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("test-key-1".to_string());
    let key = EncodingKey::from_rsa_pem(PRIVATE_KEY.as_bytes()).unwrap();
    jsonwebtoken::encode(&header, &claims, &key).unwrap()
}

fn expiry() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600
}

pub fn player_token(member_id: i64) -> String {
    mint(json!({"scope": "ROLE_USER", "memberId": member_id, "exp": expiry()}))
}

pub fn admin_token(member_id: i64) -> String {
    mint(json!({"scope": "ROLE_USER WORDONLINE_ADMIN", "memberId": member_id, "exp": expiry()}))
}

pub fn server_token() -> String {
    mint(json!({"scope": "WORDONLINE_SERVER", "exp": expiry()}))
}

pub fn expired_token() -> String {
    mint(json!({"scope": "ROLE_USER", "memberId": 1, "exp": 1_000_000}))
}

pub struct TestApp {
    pub address: SocketAddr,
    pub state: AppState,
    pub router: Router,
    shutdown: watch::Sender<bool>,
}

impl TestApp {
    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }

    pub fn ws_url(&self, token: &str) -> String {
        format!("ws://{}/ws?token={token}", self.address)
    }

    pub fn stop(&self) {
        let _ = self.shutdown.send(true);
    }
}

pub async fn start_app(hooks: AppHooks, extra: &[(&str, &str)]) -> TestApp {
    start_app_with_database(hooks, extra, None).await
}

pub async fn start_app_with_database(
    hooks: AppHooks,
    extra: &[(&str, &str)],
    pool: Option<ac_data::PgPool>,
) -> TestApp {
    let account_url = start_jwks_server().await;
    let mut pairs = vec![("ACCOUNT_SERVER_URL", account_url.as_str())];
    pairs.extend_from_slice(extra);
    let config = AppConfig::from_source(&PropertySource::from_pairs(&pairs)).unwrap();
    let (shutdown, receiver) = watch::channel(false);
    let mut state = AppState::new(Arc::new(config), hooks, receiver);
    state.lockstep_database = pool;
    if let (Some(pool), Ok(path)) = (
        &state.lockstep_database,
        std::env::var("AC_LOCKSTEP_DURABILITY_MIGRATION"),
    ) {
        let exists: bool =
            sqlx::query_scalar("SELECT to_regclass('lockstep_sessions') IS NOT NULL")
                .fetch_one(pool)
                .await
                .unwrap();
        if !exists {
            sqlx::raw_sql(&std::fs::read_to_string(path).unwrap())
                .execute(pool)
                .await
                .unwrap();
        }
    }
    let router = app_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = router
        .clone()
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    TestApp {
        address,
        state,
        router,
        shutdown,
    }
}
