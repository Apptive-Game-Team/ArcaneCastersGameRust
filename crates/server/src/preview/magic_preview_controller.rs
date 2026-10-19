//! `/api/server/magic-previews`, recorded magic previews served to the admin server.

use std::collections::HashMap;

use async_trait::async_trait;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, RETRY_AFTER};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};
use crate::exception::global_exception_handler::AppError;
use crate::preview::magic_preview_service::{MagicPreviewService, RecordingError, hash};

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

/// `MagicPreviewController`: the catalog and the recordings of [`MagicPreviewService`].
pub struct MagicPreviewController {
    service: MagicPreviewService,
}

impl MagicPreviewController {
    pub fn new(service: MagicPreviewService) -> Self {
        Self { service }
    }
}

/// Java's `ResponseStatusException`. `GlobalExceptionHandler`'s `@ExceptionHandler(Exception.class)`
/// takes it before Spring's own status resolver, so on the wire it is a 500 `error.internal`
/// whatever the status says. Kept in one place in case that handler ever learns the status.
fn response_status(_status: StatusCode, reason: &str) -> AppError {
    AppError::internal(reason)
}

#[async_trait]
impl MagicPreviewHooks for MagicPreviewController {
    async fn catalog(&self, _context: &RequestContext) -> HttpResult {
        let catalog = self.service.catalog();
        Ok((
            [(CACHE_CONTROL, "no-store"), (RETRY_AFTER, "5")],
            axum::Json(catalog),
        )
            .into_response())
    }

    async fn recording(
        &self,
        _context: &RequestContext,
        name: String,
        revision: String,
    ) -> HttpResult {
        let bytes = self.service.recording(&name, &revision).map_err(|error| {
            let status = match error {
                RecordingError::Generating => StatusCode::SERVICE_UNAVAILABLE,
                RecordingError::RevisionChanged => StatusCode::CONFLICT,
                RecordingError::Unavailable => StatusCode::NOT_FOUND,
            };
            response_status(status, &error.to_string())
        })?;
        let etag = format!("\"{}\"", hash(&bytes));
        Ok((
            [
                (CONTENT_TYPE, "application/json".to_string()),
                (CACHE_CONTROL, "no-store".to_string()),
                (ETAG, etag),
            ],
            bytes,
        )
            .into_response())
    }
}
