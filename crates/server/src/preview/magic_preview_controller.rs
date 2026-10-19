//! `/api/server/magic-previews`, recorded magic previews served to the admin server.

use std::collections::HashMap;

use async_trait::async_trait;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::routing::get;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};
use crate::exception::global_exception_handler::AppError;

#[async_trait]
pub trait MagicPreviewHooks: Send + Sync {
    /// `GET /api/server/magic-previews`: the catalog with `Cache-Control: no-store` and
    /// `Retry-After: 5`.
    async fn catalog(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/server/magic-previews/{name}?revision=`: the recording as JSON bytes.
    async fn recording(
        &self,
        _context: &RequestContext,
        _name: String,
        _revision: String,
    ) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/server/magic-previews", get(catalog))
        .route("/api/server/magic-previews/{name}", get(recording))
}

async fn catalog(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state.hooks.magic_preview.catalog(&context).await
    };
    respond(&context, result.await)
}

async fn recording(
    State(state): State<AppState>,
    context: RequestContext,
    Path(name): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let result = async {
        // A missing required `@RequestParam` is an internal error in Java.
        let revision = query.get("revision").cloned().ok_or_else(|| {
            AppError::internal("Required request parameter 'revision' for method parameter type String is not present")
        })?;
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state
            .hooks
            .magic_preview
            .recording(&context, name, revision)
            .await
    };
    respond(&context, result.await)
}
