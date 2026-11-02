//! The public app on `PORT`: every Java route behind CORS, the JWT filter and the
//! `authenticated()` rule.

use axum::Router;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::Response;
use axum::routing::get;

use crate::app_state::{AppState, respond};
use crate::auth::config::cors_config::cors_filter;
use crate::auth::config::jwt_authentication_filter::jwt_authentication_filter;
use crate::auth::config::web_security_config::{RequestContext, authorize_http_requests};
use crate::auth::controller::health_check_controller::healthcheck;
use crate::bot::controller::bot_persona_controller;
use crate::config::request_logging_filter::request_logging_filter;
use crate::debug::controller::debug_controller;
use crate::exception::global_exception_handler::AppError;
use crate::game::controller::parameter_controller;
use crate::playground::{playground_controller, playground_server_controller};
use crate::preview::magic_preview_controller;
use crate::server::controller::server_state_controller;
use crate::session::controller::session_server_controller;
use crate::websocket::web_socket_config;

pub fn app_router(state: AppState) -> Router {
    app_router_with(state, Router::new())
}

/// [`app_router`] plus `extra` routes behind the same layers (the local session route of a
/// locally hosted server).
pub fn app_router_with(state: AppState, extra: Router<AppState>) -> Router {
    let mut router = Router::new()
        .route("/healthcheck", get(healthcheck))
        .merge(session_server_controller::routes())
        .merge(server_state_controller::routes())
        .merge(parameter_controller::routes())
        .merge(bot_persona_controller::routes())
        .merge(debug_controller::routes())
        .merge(magic_preview_controller::routes())
        .merge(crate::tutorial::tutorial_controller::routes())
        .merge(crate::tutorial::tutorial_server_controller::routes())
        .merge(web_socket_config::routes())
        .merge(extra);
    if state.config.playground.enabled {
        router = router
            .merge(playground_controller::routes())
            .merge(playground_server_controller::routes());
    }
    // Layers run outermost last-added first: CORS, JWT, authenticated(), request logging.
    router
        .fallback(unmapped)
        .method_not_allowed_fallback(unmapped)
        .layer(from_fn(request_logging_filter))
        .layer(from_fn(authorize_http_requests))
        .layer(from_fn_with_state(state.clone(), jwt_authentication_filter))
        .layer(from_fn(cors_filter))
        .with_state(state)
}

/// Spring raises `NoResourceFoundException` or `HttpRequestMethodNotSupportedException`, and
/// the catch-all exception handler turns both into 500.
async fn unmapped(context: RequestContext) -> Response {
    respond(
        &context,
        Err(AppError::internal("No static resource or method mapping")),
    )
}
