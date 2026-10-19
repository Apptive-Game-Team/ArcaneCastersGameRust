//! `/api/dev/playgrounds/{id}`, the administrator playground. Not `permitAll`, so an anonymous
//! caller is stopped by the filter chain (403) before method security.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{delete, get, post};

use crate::app_state::{AppState, respond};
use crate::auth::config::web_security_config::{ADMINS, RequestContext, pre_authorize};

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
