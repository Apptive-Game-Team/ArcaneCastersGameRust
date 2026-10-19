//! The `/ws` endpoint: JWT handshake check, then a STOMP session.

use axum::Router;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::{RawQuery, State, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use ac_protocol::stomp::DEFAULT_BUFFER_SIZE_LIMIT;

use crate::app_state::AppState;
use crate::websocket::jwt_handshake_interceptor::before_handshake;
use crate::websocket::stomp_session;

/// The STOMP subprotocols Spring's handler advertises.
const SUPPORTED_PROTOCOLS: [&str; 3] = ["v12.stomp", "v11.stomp", "v10.stomp"];

pub fn routes() -> Router<AppState> {
    Router::new().route("/ws", get(web_socket_endpoint))
}

async fn web_socket_endpoint(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    // The handshake interceptor runs before the upgrade is validated, as in Spring.
    if !before_handshake(&state.jwt_provider, query.as_deref()).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let upgrade = match upgrade {
        Ok(upgrade) => upgrade,
        Err(rejection) => return rejection.into_response(),
    };
    upgrade
        .protocols(SUPPORTED_PROTOCOLS)
        .max_message_size(DEFAULT_BUFFER_SIZE_LIMIT)
        .on_upgrade(move |socket| stomp_session::run(socket, state))
}
