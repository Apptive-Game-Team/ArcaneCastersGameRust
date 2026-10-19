//! `/api/admin/bots`, bot persona administration for `SUPER_ADMIN` and `WORDONLINE_ADMIN`.

use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::get;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{ADMINS, RequestContext, pre_authorize};
use crate::exception::global_exception_handler::{AppError, parse_path_long};

#[async_trait]
pub trait BotPersonaHooks: Send + Sync {
    /// `GET /api/admin/bots`.
    async fn find_all(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/admin/bots/{id}`; 404 with an empty body when absent.
    async fn find_by_id(&self, _context: &RequestContext, _id: i64) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/admin/bots`, body `BotPersonaRequestDto`.
    async fn create(&self, _context: &RequestContext, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `PUT /api/admin/bots/{id}`, body `BotPersonaRequestDto`.
    async fn update(&self, _context: &RequestContext, _id: i64, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `DELETE /api/admin/bots/{id}`; 204.
    async fn delete(&self, _context: &RequestContext, _id: i64) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/admin/bots", get(find_all).post(create))
        .route(
            "/api/admin/bots/{id}",
            get(find_by_id).put(update).delete(delete),
        )
}

async fn find_all(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.find_all(&context).await
    };
    respond(&context, result.await)
}

async fn find_by_id(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_path_long("id", &id)?;
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.find_by_id(&context, id).await
    };
    respond(&context, result.await)
}

async fn create(State(state): State<AppState>, context: RequestContext, body: Bytes) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.create(&context, body).await
    };
    respond(&context, result.await)
}

async fn update(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let result = async {
        let id = parse_path_long("id", &id)?;
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.update(&context, id, body).await
    };
    respond(&context, result.await)
}

async fn delete(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_path_long("id", &id)?;
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.delete(&context, id).await
    };
    respond(&context, result.await)
}
