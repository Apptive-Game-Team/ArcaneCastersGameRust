//! `/api/dev/playgrounds/{id}`, the administrator playground. Not `permitAll`, so an anonymous
//! caller is stopped by the filter chain (403) before method security.

use std::sync::Arc;

use ac_protocol::common::Master as WireMaster;
use ac_protocol::playground::playground_controller::{Cast, Clear, Immunity};
use ac_protocol::playground::playground_server_controller::Create;
use ac_sim::game::dto::Master;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::game_loop::LastSnapshot;
use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use tokio::sync::oneshot;

use super::PlaygroundHooks;
use super::playground_loop::{COMMAND_TIMEOUT, QUEUE_FULL};
use super::playground_service::{PlaygroundService, response_status};
use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{ADMINS, RequestContext, pre_authorize};
use crate::debug::service::debug_service::{to_sim_master, to_sim_vector};
use crate::exception::global_exception_handler::{AppError, read_json_body};
use crate::session::controller::session_server_controller::blocking;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/dev/playgrounds/{id}/magics", get(magics))
        .route("/api/dev/playgrounds/{id}/cast", post(cast))
        .route("/api/dev/playgrounds/{id}/clear", post(clear))
        .route("/api/dev/playgrounds/{id}/immunity", post(immunity))
        .route("/api/dev/playgrounds/{id}/snapshot", get(snapshot))
        .route("/api/dev/playgrounds/{id}", delete(close))
}

async fn magics(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.playground.magics(&context, id).await
    };
    respond(&context, result.await)
}

async fn cast(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.playground.cast(&context, id, body).await
    };
    respond(&context, result.await)
}

async fn clear(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.playground.clear(&context, id, body).await
    };
    respond(&context, result.await)
}

async fn immunity(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.playground.immunity(&context, id, body).await
    };
    respond(&context, result.await)
}

async fn snapshot(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.playground.snapshot(&context, id).await
    };
    respond(&context, result.await)
}

async fn close(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.playground.close(&context, id).await
    };
    respond(&context, result.await)
}

/// `PlaygroundController` and `PlaygroundServerController`: both delegate to
/// [`PlaygroundService`], and the router reaches them through one [`PlaygroundHooks`].
pub struct PlaygroundController {
    service: Arc<PlaygroundService>,
}

impl PlaygroundController {
    pub fn new(service: Arc<PlaygroundService>) -> Self {
        Self { service }
    }
}

fn json<T: serde::Serialize>(body: &T) -> Response {
    (StatusCode::OK, axum::Json(body)).into_response()
}

/// `principal.memberId`, unboxed to `long` in Java: a token without one is a
/// `NullPointerException`, which the catch-all handler answers with 500.
fn member_id(context: &RequestContext) -> Result<i64, AppError> {
    context
        .principal()?
        .member_id
        .ok_or_else(|| AppError::internal("principal.memberId is null"))
}

#[async_trait]
impl PlaygroundHooks for PlaygroundController {
    async fn magics(&self, context: &RequestContext, id: String) -> HttpResult {
        self.service.owned_loop(&id, member_id(context)?)?;
        let service = self.service.clone();
        let magics = blocking(move || service.magics()).await?;
        Ok(json(&magics))
    }

    async fn cast(&self, context: &RequestContext, id: String, body: Bytes) -> HttpResult {
        let request: Cast = read_json_body(&body)?;
        let state = self.service.owned_loop(&id, member_id(context)?)?;
        let master = PlaygroundService::require_side(request.master.map(to_sim_master))?;
        let target = request.position.map(to_sim_vector);
        let service = self.service.clone();
        let command_state = state.clone();
        let magic_id = request.magic_id;
        let reply = state
            .command("playgroundCast", move |game_context: &GameContext| {
                service.cast(&command_state, game_context, magic_id, Some(master), target)
            })
            .await?;
        Ok(json(&reply))
    }

    async fn clear(&self, context: &RequestContext, id: String, body: Bytes) -> HttpResult {
        let request: Clear = read_json_body(&body)?;
        let state = self.service.owned_loop(&id, member_id(context)?)?;
        let side = match request.master {
            Some(WireMaster::None) => Master::None,
            other => PlaygroundService::require_side(other.map(to_sim_master))?,
        };
        let command_state = state.clone();
        let reply = state
            .command("playgroundClear", move |game_context: &GameContext| {
                Ok(command_state.clear(game_context, side))
            })
            .await?;
        Ok(json(&reply))
    }

    async fn immunity(&self, context: &RequestContext, id: String, body: Bytes) -> HttpResult {
        let request: Immunity = read_json_body(&body)?;
        let state = self.service.owned_loop(&id, member_id(context)?)?;
        let side = PlaygroundService::require_side(request.master.map(to_sim_master))?;
        let command_state = state.clone();
        let enabled = request.enabled;
        let reply = state
            .command("playgroundImmunity", move |_: &GameContext| {
                command_state.set_immune(side, enabled)
            })
            .await?;
        Ok(json(&reply))
    }

    /// Java reads the last snapshot straight from the HTTP thread. The port's snapshot lives on
    /// the loop thread, so it is read by a queued action, under the same three second limit as a
    /// command.
    async fn snapshot(&self, context: &RequestContext, id: String) -> HttpResult {
        let member_id = member_id(context)?;
        let state = self.service.owned_loop(&id, member_id)?;
        if !state.accepts_commands() {
            return Err(response_status(StatusCode::GONE, "Playground closed."));
        }
        let (sender, receiver) = oneshot::channel();
        let submitted = state.session_object().submit_action(
            "playgroundSnapshot",
            move |game_context: &GameContext| {
                if let Some(last_snapshot) = game_context.service::<LastSnapshot>() {
                    let _ = sender.send(last_snapshot.get_last_snapshot(game_context, member_id));
                }
            },
        );
        if !submitted {
            return Err(AppError::internal(QUEUE_FULL));
        }
        match tokio::time::timeout(COMMAND_TIMEOUT, receiver).await {
            Ok(Ok(snapshot)) => Ok(json(&snapshot)),
            Ok(Err(_)) | Err(_) => Err(AppError::internal(
                "java.util.concurrent.TimeoutException: playground snapshot",
            )),
        }
    }

    async fn close(&self, context: &RequestContext, id: String) -> HttpResult {
        let state = self.service.owned_loop(&id, member_id(context)?)?;
        let command_state = state.clone();
        let reply = state
            .command("playgroundClose", move |_: &GameContext| {
                command_state.end("CLOSED");
                Ok(command_state.reply(true, "Playground closed."))
            })
            .await?;
        Ok(json(&reply))
    }

    async fn create(&self, _context: &RequestContext, body: Bytes) -> HttpResult {
        let request: Create = read_json_body(&body)?;
        let service = self.service.clone();
        let info = blocking(move || service.create(request.owner_id)).await??;
        Ok(json(&info))
    }

    fn accepting_playground_owner(&self, session_id: &str) -> Option<i64> {
        let state = self.service.registry().get(session_id)?;
        state
            .accepts_commands()
            .then(|| state.session_object().get_left_user_id())
    }
}
