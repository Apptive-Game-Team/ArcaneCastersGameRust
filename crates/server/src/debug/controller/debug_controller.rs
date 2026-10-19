//! `/api/debug`, administrator test games and spawning. `permitAll` in the filter chain, so an
//! anonymous caller reaches method security and gets 401.

use std::collections::HashMap;

use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::routing::{get, post};

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{ADMINS, RequestContext, pre_authorize};
use crate::exception::global_exception_handler::{AppError, parse_path_long};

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
