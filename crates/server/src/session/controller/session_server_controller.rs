//! `/api/server/game-sessions`, called by the lobby with a `WORDONLINE_SERVER` token.

use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{get, post};

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};
use crate::exception::global_exception_handler::AppError;

/// Filled in by the session track. Every method runs after the authority check.
#[async_trait]
pub trait SessionServerHooks: Send + Sync {
    /// `POST /api/server/game-sessions`, body `CreateSessionRequest`.
    async fn create_game_session(&self, _context: &RequestContext, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/server/game-sessions/{sessionId}/active`.
    async fn is_game_session_active(
        &self,
        _context: &RequestContext,
        _session_id: String,
    ) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/server/game-sessions/length`.
    async fn get_sessions_length(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/server/game-sessions`.
    async fn get_game_sessions(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/server/game-sessions",
            post(create_game_session).get(get_game_sessions),
        )
        .route("/api/server/game-sessions/length", get(get_sessions_length))
        .route(
            "/api/server/game-sessions/{session_id}/active",
            get(is_game_session_active),
        )
}

async fn create_game_session(
    State(state): State<AppState>,
    context: RequestContext,
    body: Bytes,
) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state
            .hooks
            .session_server
            .create_game_session(&context, body)
            .await
    };
    respond(&context, result.await)
}

async fn is_game_session_active(
    State(state): State<AppState>,
    context: RequestContext,
    Path(session_id): Path<String>,
) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state
            .hooks
            .session_server
            .is_game_session_active(&context, session_id)
            .await
    };
    respond(&context, result.await)
}

async fn get_sessions_length(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state
            .hooks
            .session_server
            .get_sessions_length(&context)
            .await
    };
    respond(&context, result.await)
}

async fn get_game_sessions(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state.hooks.session_server.get_game_sessions(&context).await
    };
    respond(&context, result.await)
}
