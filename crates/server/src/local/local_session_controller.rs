//! Port of `J/local/LocalSessionController.java`.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;

use super::local_session_request::LocalSessionRequest;
use super::local_session_service::LocalSessionService;
use crate::app_state::{AppState, respond};
use crate::auth::config::web_security_config::RequestContext;
use crate::exception::global_exception_handler::read_json_body;
use crate::session::controller::session_server_controller::blocking;

/// The desktop client hands this server the session the lobby issued. Authenticated like every
/// other request, which on a locally hosted server means the init token and nothing else.
pub fn routes(local_session_service: Arc<LocalSessionService>) -> Router<AppState> {
    Router::new().route(
        "/api/local/sessions",
        post(move |context: RequestContext, body: Bytes| {
            create_session(local_session_service.clone(), context, body)
        }),
    )
}

async fn create_session(
    local_session_service: Arc<LocalSessionService>,
    context: RequestContext,
    body: Bytes,
) -> Response {
    let result = async {
        let request: LocalSessionRequest = read_json_body(&body)?;
        let response = blocking(move || local_session_service.create(&request)).await??;
        Ok((StatusCode::CREATED, axum::Json(response)).into_response())
    };
    respond(&context, result.await)
}
