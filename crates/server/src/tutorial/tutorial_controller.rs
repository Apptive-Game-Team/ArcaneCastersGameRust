use std::sync::Arc;

use ac_protocol::tutorial::{Command, Create, Reply};
use async_trait::async_trait;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;

use super::tutorial_service::TutorialService;
use super::{TutorialError, error};
use crate::app_state::AppState;
use crate::auth::config::web_security_config::RequestContext;
use crate::exception::global_exception_handler::read_json_body;

#[async_trait]
pub trait TutorialHooks: Send + Sync {
    async fn create(&self, _context: &RequestContext, _body: Bytes) -> Response {
        StatusCode::NOT_IMPLEMENTED.into_response()
    }
    async fn state(&self, _context: &RequestContext, _id: String, _after_frame: i32) -> Response {
        StatusCode::NOT_IMPLEMENTED.into_response()
    }
    async fn command(&self, _context: &RequestContext, _id: String, _body: Bytes) -> Response {
        StatusCode::NOT_IMPLEMENTED.into_response()
    }
    async fn close(&self, _context: &RequestContext, _id: String) -> Response {
        StatusCode::NOT_IMPLEMENTED.into_response()
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/tutorial/battles/{id}/state", get(state))
        .route("/api/tutorial/battles/{id}/command", post(command))
        .route("/api/tutorial/battles/{id}", delete(close))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StateQuery {
    after_frame: i32,
}

async fn state(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    Query(query): Query<StateQuery>,
) -> Response {
    state
        .hooks
        .tutorial
        .state(&context, id, query.after_frame)
        .await
}
async fn command(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    state.hooks.tutorial.command(&context, id, body).await
}
async fn close(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    state.hooks.tutorial.close(&context, id).await
}

fn owner(context: &RequestContext) -> Result<i64, TutorialError> {
    context
        .principal
        .as_ref()
        .and_then(|p| p.member_id)
        .filter(|id| *id > 0)
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Authentication required"))
}
fn response<T: serde::Serialize>(result: Result<T, TutorialError>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => error.into_response(),
    }
}

pub struct TutorialController(pub Arc<TutorialService>);

#[async_trait]
impl TutorialHooks for TutorialController {
    async fn create(&self, context: &RequestContext, body: Bytes) -> Response {
        let request = match read_json_body::<Create>(&body) {
            Ok(request) => request,
            Err(error) => return error.into_response_for(context.locale),
        };
        let service = self.0.clone();
        match tokio::task::spawn_blocking(move || service.create(request)).await {
            Ok(result) => response(result),
            Err(_) => {
                error(StatusCode::SERVICE_UNAVAILABLE, "Tutorial did not start").into_response()
            }
        }
    }
    async fn state(&self, context: &RequestContext, id: String, after_frame: i32) -> Response {
        let owner = match owner(context) {
            Ok(owner) => owner,
            Err(error) => return error.into_response(),
        };
        response(self.0.state(&id, owner, after_frame).await)
    }
    async fn command(&self, context: &RequestContext, id: String, body: Bytes) -> Response {
        let request = match read_json_body::<Command>(&body) {
            Ok(request) => request,
            Err(error) => return error.into_response_for(context.locale),
        };
        let owner = match owner(context) {
            Ok(owner) => owner,
            Err(error) => return error.into_response(),
        };
        response(
            self.0
                .command(&id, owner, request)
                .await
                .map(|_| Reply { accepted: true }),
        )
    }
    async fn close(&self, context: &RequestContext, id: String) -> Response {
        let owner = match owner(context) {
            Ok(owner) => owner,
            Err(error) => return error.into_response(),
        };
        let service = self.0.clone();
        match tokio::task::spawn_blocking(move || service.close(&id, owner)).await {
            Ok(result) => response(result.map(|_| Reply { accepted: true })),
            Err(_) => {
                error(StatusCode::SERVICE_UNAVAILABLE, "Tutorial close failed").into_response()
            }
        }
    }
}
