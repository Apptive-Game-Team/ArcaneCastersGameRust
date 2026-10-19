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

/// `ServerStateController`.
pub struct ServerStateController {
    store: std::sync::Arc<dyn crate::store::GameStore>,
    session_service: std::sync::Arc<crate::session::service::session_service::SessionService>,
}

impl ServerStateController {
    pub fn new(
        store: std::sync::Arc<dyn crate::store::GameStore>,
        session_service: std::sync::Arc<crate::session::service::session_service::SessionService>,
    ) -> Self {
        Self {
            store,
            session_service,
        }
    }
}

#[async_trait]
impl ServerStateHooks for ServerStateController {
    async fn set_state_draining(&self, _context: &RequestContext) -> HttpResult {
        use ac_data::server::server_repository::ServerState;
        use axum::response::IntoResponse;

        let store = self.store.clone();
        let session_service = self.session_service.clone();
        crate::session::controller::session_server_controller::blocking(move || {
            store.set_server_status(ServerState::Draining)?;
            session_service.submit_session_num_change();
            Ok::<(), ac_data::DataError>(())
        })
        .await?
        .map_err(AppError::internal)?;
        Ok(axum::http::StatusCode::OK.into_response())
    }
}
