//! `POST /api/admin/invalidate`, called by the admin server after it edits parameters.

use async_trait::async_trait;
use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};
use crate::exception::global_exception_handler::AppError;

#[async_trait]
pub trait ParameterHooks: Send + Sync {
    /// Java answers 200 with an empty body.
    async fn invalidate_parameter_cache(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/admin/invalidate", post(invalidate_parameter_cache))
}

async fn invalidate_parameter_cache(
    State(state): State<AppState>,
    context: RequestContext,
) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state
            .hooks
            .parameter
            .invalidate_parameter_cache(&context)
            .await
    };
    respond(&context, result.await)
}

/// `ParameterController`: clears, in Java's order, the parameter cache, the magic parser, the
/// bot's tag lookups and the magic previews.
pub struct ParameterController {
    caches: Vec<std::sync::Arc<dyn crate::game::service::cache_invalidation::CacheInvalidation>>,
}

impl ParameterController {
    pub fn new(
        caches: Vec<
            std::sync::Arc<dyn crate::game::service::cache_invalidation::CacheInvalidation>,
        >,
    ) -> Self {
        Self { caches }
    }
}

#[async_trait]
impl ParameterHooks for ParameterController {
    async fn invalidate_parameter_cache(&self, _context: &RequestContext) -> HttpResult {
        use axum::response::IntoResponse;

        // Each cache reads the database again, which blocks on the runtime, so the work runs on
        // the blocking pool rather than on a runtime worker.
        let caches = self.caches.clone();
        tokio::task::spawn_blocking(move || {
            for cache in &caches {
                cache.invalidate_cache();
            }
        })
        .await
        .map_err(AppError::internal)?;
        Ok(axum::http::StatusCode::OK.into_response())
    }
}
