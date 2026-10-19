//! `/api/server/servers/mine/state/draining`, called by CI/CD before a deploy swap.

use async_trait::async_trait;
use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_CICD, pre_authorize};
use crate::exception::global_exception_handler::AppError;

#[async_trait]
pub trait ServerStateHooks: Send + Sync {
    /// `POST /api/server/servers/mine/state/draining`. Java answers 200 with an empty body.
    async fn set_state_draining(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/server/servers/mine/state/draining",
        post(set_state_draining),
    )
}

async fn set_state_draining(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_CICD])?;
        state.hooks.server_state.set_state_draining(&context).await
    };
    respond(&context, result.await)
}
