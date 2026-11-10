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
    async fn available_learned_bots(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }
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
        .route("/api/server/learned-bots", get(available_learned_bots))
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

async fn available_learned_bots(
    State(state): State<AppState>,
    context: RequestContext,
) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state
            .hooks
            .session_server
            .available_learned_bots(&context)
            .await
    };
    respond(&context, result.await)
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

/// Runs blocking work (database, the first-tick wait) off the async runtime.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(format!("blocking task failed: {error}")))
}

/// `SessionServerController`.
pub struct SessionServerController {
    session_service: std::sync::Arc<crate::session::service::session_service::SessionService>,
    store: std::sync::Arc<dyn crate::store::GameStore>,
    server_url: String,
    instance_id: String,
}

impl SessionServerController {
    pub fn new(
        session_service: std::sync::Arc<crate::session::service::session_service::SessionService>,
        store: std::sync::Arc<dyn crate::store::GameStore>,
        server_url: String,
        instance_id: String,
    ) -> Self {
        Self {
            session_service,
            store,
            server_url,
            instance_id,
        }
    }

    fn to_response(
        &self,
        attempt_id: Option<String>,
        session_id: Option<String>,
        ready: bool,
        map_type: Option<ac_sim::game::domain::map::game_map::GameMap>,
    ) -> ac_protocol::session::dto::session_ready_response::SessionReadyResponse {
        ac_protocol::session::dto::session_ready_response::SessionReadyResponse {
            attempt_id,
            session_id,
            ready,
            server_url: Some(self.server_url.clone()),
            web_socket_url: Some(format!("{}/ws", self.server_url)),
            instance_id: Some(self.instance_id.clone()),
            map_type: map_type.map(crate::session::service::session_service::to_wire_map),
        }
    }
}

fn json<T: serde::Serialize>(status: axum::http::StatusCode, body: &T) -> Response {
    use axum::response::IntoResponse;
    (status, axum::Json(body)).into_response()
}

#[async_trait]
impl SessionServerHooks for SessionServerController {
    async fn available_learned_bots(&self, _context: &RequestContext) -> HttpResult {
        let service = self.session_service.clone();
        let available = blocking(move || service.available_learned_bots()).await?;
        Ok(json(axum::http::StatusCode::OK, &available))
    }
    async fn create_game_session(&self, _context: &RequestContext, body: Bytes) -> HttpResult {
        use ac_data::server::server_repository::ServerState;
        use ac_protocol::common::SessionType;
        use ac_protocol::session::dto::create_session_request::CreateSessionRequest;
        use axum::http::StatusCode;

        use crate::exception::global_exception_handler::read_json_body;

        let request: CreateSessionRequest = read_json_body(&body)?;
        let session_dto = request
            .to_session_dto()
            .map_err(|error| AppError::IllegalArgument(error.to_string()))?;
        if session_dto.session_type == Some(SessionType::Playground) {
            return Ok(json(
                StatusCode::BAD_REQUEST,
                &self.to_response(request.attempt_id, request.session_id, false, None),
            ));
        }

        if self.store.current_server_state() != ServerState::Active {
            return Ok(json(
                StatusCode::BAD_REQUEST,
                &self.to_response(request.attempt_id, request.session_id, false, None),
            ));
        }

        let session_service = self.session_service.clone();
        let attempt_id = request.attempt_id.clone();
        let result = blocking(move || {
            session_service.create_session_for_attempt(attempt_id.as_deref(), &session_dto)
        })
        .await?
        .map_err(AppError::from)?;
        Ok(json(
            StatusCode::OK,
            &self.to_response(
                Some(result.attempt_id),
                Some(result.session_id),
                result.ready,
                result.map_type,
            ),
        ))
    }

    async fn is_game_session_active(
        &self,
        _context: &RequestContext,
        session_id: String,
    ) -> HttpResult {
        let value = self.session_service.is_session_active(&session_id);
        Ok(json(
            axum::http::StatusCode::OK,
            &ac_protocol::session::dto::simple_boolean_dto::SimpleBooleanDto { value },
        ))
    }

    async fn get_sessions_length(&self, _context: &RequestContext) -> HttpResult {
        let length = self.session_service.get_active_sessions() as i32;
        Ok(json(
            axum::http::StatusCode::OK,
            &ac_protocol::session::dto::session_length_dto::SessionLengthDto { length },
        ))
    }

    async fn get_game_sessions(&self, _context: &RequestContext) -> HttpResult {
        let rooms = self
            .session_service
            .get_all_active_sessions_info(&self.server_url);
        Ok(json(
            axum::http::StatusCode::OK,
            &ac_protocol::session::dto::room_list_dto::RoomListDto { rooms },
        ))
    }
}
