//! `/api/debug`, administrator test games and spawning. `permitAll` in the filter chain, so an
//! anonymous caller reaches method security and gets 401.

use std::collections::HashMap;
use std::sync::Arc;

use ac_protocol::common::Master;
use ac_protocol::debug::dto::debug_action_response_dto::DebugActionResponseDto;
use ac_protocol::debug::dto::debug_game_request_dto::DebugGameRequestDto;
use ac_protocol::debug::dto::debug_spawn_prefab_request_dto::DebugSpawnPrefabRequestDto;
use ac_protocol::debug::dto::debug_summon_magic_request_dto::DebugSummonMagicRequestDto;
use ac_protocol::session::dto::room_list_dto::RoomListDto;
use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tracing::info;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{ADMINS, RequestContext, pre_authorize};
use crate::debug::service::debug_service::DebugService;
use crate::exception::global_exception_handler::{AppError, parse_path_long, read_json_body};
use crate::session::controller::session_server_controller::blocking;

#[async_trait]
pub trait DebugHooks: Send + Sync {
    /// `POST /api/debug/game/pve/{scenarioId}`.
    async fn create_pve_game(&self, _context: &RequestContext, _scenario_id: i64) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/debug/game/{side}?scenarioId=`; `side` is `left`, `right` or anything else
    /// (400 with an empty body in Java).
    async fn create_game(
        &self,
        _context: &RequestContext,
        _side: String,
        _scenario_id: Option<i64>,
    ) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/debug/magic`, body `DebugSummonMagicRequestDto`.
    async fn summon_magic(&self, _context: &RequestContext, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/debug/magics`.
    async fn get_magics(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/debug/prefab`, body `DebugSpawnPrefabRequestDto`.
    async fn spawn_prefab(&self, _context: &RequestContext, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/debug/prefabs`.
    async fn get_prefabs(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/debug/game-sessions`.
    async fn get_game_sessions(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/debug/game/pve/{scenario_id}", post(create_pve_game))
        .route("/api/debug/game/{side}", post(create_game))
        .route("/api/debug/magic", post(summon_magic))
        .route("/api/debug/magics", get(get_magics))
        .route("/api/debug/prefab", post(spawn_prefab))
        .route("/api/debug/prefabs", get(get_prefabs))
        .route("/api/debug/game-sessions", get(get_game_sessions))
}

async fn create_pve_game(
    State(state): State<AppState>,
    context: RequestContext,
    Path(scenario_id): Path<String>,
) -> Response {
    let result = async {
        let scenario_id = parse_path_long("scenarioId", &scenario_id)?;
        pre_authorize(&context, &ADMINS)?;
        state
            .hooks
            .debug
            .create_pve_game(&context, scenario_id)
            .await
    };
    respond(&context, result.await)
}

async fn create_game(
    State(state): State<AppState>,
    context: RequestContext,
    Path(side): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let result = async {
        let scenario_id = match query.get("scenarioId") {
            None => None,
            Some(value) if value.is_empty() => None,
            Some(value) => Some(parse_path_long("scenarioId", value)?),
        };
        pre_authorize(&context, &ADMINS)?;
        state
            .hooks
            .debug
            .create_game(&context, side, scenario_id)
            .await
    };
    respond(&context, result.await)
}

async fn summon_magic(
    State(state): State<AppState>,
    context: RequestContext,
    body: Bytes,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.debug.summon_magic(&context, body).await
    };
    respond(&context, result.await)
}

async fn get_magics(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.debug.get_magics(&context).await
    };
    respond(&context, result.await)
}

async fn spawn_prefab(
    State(state): State<AppState>,
    context: RequestContext,
    body: Bytes,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.debug.spawn_prefab(&context, body).await
    };
    respond(&context, result.await)
}

async fn get_prefabs(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.debug.get_prefabs(&context).await
    };
    respond(&context, result.await)
}

async fn get_game_sessions(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.debug.get_game_sessions(&context).await
    };
    respond(&context, result.await)
}

/// `DebugController`.
pub struct DebugController {
    debug_service: Arc<DebugService>,
    server_url: String,
    lockstep: Option<Arc<crate::lockstep::LockstepRegistry>>,
}

impl DebugController {
    pub fn new(debug_service: Arc<DebugService>, server_url: String) -> Self {
        Self {
            debug_service,
            server_url,
            lockstep: None,
        }
    }

    pub fn with_lockstep(mut self, registry: Arc<crate::lockstep::LockstepRegistry>) -> Self {
        self.lockstep = Some(registry);
        self
    }
}

fn json<T: serde::Serialize>(status: StatusCode, body: &T) -> Response {
    (status, axum::Json(body)).into_response()
}

/// `ResponseEntity.ok(response)`, or `badRequest().body(response)` when it failed.
fn action(response: DebugActionResponseDto) -> Response {
    let status = if response.success {
        StatusCode::OK
    } else {
        StatusCode::BAD_REQUEST
    };
    json(status, &response)
}

/// `principal.memberId`; Java unboxes it into a `long` record component, so a token without one
/// is a `NullPointerException` and a 500.
fn member_id(context: &RequestContext) -> Result<i64, AppError> {
    context
        .principal()?
        .member_id
        .ok_or_else(|| AppError::internal("principal.memberId is null"))
}

#[async_trait]
impl DebugHooks for DebugController {
    async fn create_pve_game(&self, context: &RequestContext, scenario_id: i64) -> HttpResult {
        info!("createPveGame scenarioId {scenario_id}");
        let request = DebugGameRequestDto {
            side: Some(Master::LeftPlayer),
            user_id: member_id(context)?,
            scenario_id: Some(scenario_id),
        };
        let service = self.debug_service.clone();
        let response = blocking(move || service.enter_pve_session(&request)).await??;
        Ok(json(StatusCode::OK, &response))
    }

    async fn create_game(
        &self,
        context: &RequestContext,
        side: String,
        scenario_id: Option<i64>,
    ) -> HttpResult {
        info!("createGame side {side}, scenarioId {scenario_id:?}");
        let service = self.debug_service.clone();

        if side.eq_ignore_ascii_case("practice") {
            let request = DebugGameRequestDto {
                side: Some(Master::LeftPlayer),
                user_id: member_id(context)?,
                scenario_id,
            };
            let response = blocking(move || service.enter_practice_session(&request)).await??;
            return Ok(json(StatusCode::OK, &response));
        }

        let master = if side.eq_ignore_ascii_case("left") {
            Master::LeftPlayer
        } else if side.eq_ignore_ascii_case("right") {
            Master::RightPlayer
        } else {
            return Ok(StatusCode::BAD_REQUEST.into_response());
        };
        let request = DebugGameRequestDto {
            side: Some(master),
            user_id: member_id(context)?,
            scenario_id: None,
        };
        let response = blocking(move || service.enter_test_session(&request)).await??;
        Ok(json(StatusCode::OK, &response))
    }

    async fn summon_magic(&self, _context: &RequestContext, body: Bytes) -> HttpResult {
        let request: DebugSummonMagicRequestDto = read_json_body(&body)?;
        info!(
            "summonMagic sessionId: {:?}, magicId: {:?}, master: {:?}",
            request.session_id, request.magic_id, request.master
        );
        let service = self.debug_service.clone();
        let response = blocking(move || service.summon_magic(&request)).await??;
        Ok(action(response))
    }

    async fn get_magics(&self, _context: &RequestContext) -> HttpResult {
        let service = self.debug_service.clone();
        let magics = blocking(move || service.get_magic_list()).await?;
        Ok(json(StatusCode::OK, &magics))
    }

    async fn spawn_prefab(&self, _context: &RequestContext, body: Bytes) -> HttpResult {
        let request: DebugSpawnPrefabRequestDto = read_json_body(&body)?;
        info!(
            "spawnPrefab sessionId: {:?}, prefabId: {:?}, master: {:?}",
            request.session_id, request.prefab_id, request.master
        );
        let service = self.debug_service.clone();
        let response = blocking(move || service.spawn_prefab(&request)).await??;
        Ok(action(response))
    }

    async fn get_prefabs(&self, _context: &RequestContext) -> HttpResult {
        Ok(json(StatusCode::OK, &self.debug_service.get_prefab_list()))
    }

    async fn get_game_sessions(&self, _context: &RequestContext) -> HttpResult {
        let mut rooms = self
            .debug_service
            .session_service()
            .get_all_active_sessions_info(&self.server_url);
        if let Some(registry) = &self.lockstep {
            registry
                .append_active_rooms(&mut rooms, &self.server_url)
                .map_err(AppError::internal)?;
        }
        Ok(json(StatusCode::OK, &RoomListDto { rooms }))
    }
}
