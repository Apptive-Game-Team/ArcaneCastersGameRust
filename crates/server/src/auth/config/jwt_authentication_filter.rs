//! Reads `Authorization`, verifies the JWT and stores the principal on the request.
//!
//! Like Java, a request with no `Authorization` header passes through anonymous, and one with a
//! header that does not verify is rejected with 401 before any route runs, even on a
//! `permitAll` path. Java writes that 401 through `sendError`, whose error page dispatch is
//! itself blocked by the security chain, so the body is empty.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::app_state::AppState;
use crate::auth::config::jwt_provider::JWT_PREFIX;
use crate::auth::config::web_security_config::Authentication;

pub async fn jwt_authentication_filter(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let token = request
        .headers()
        .get(AUTHORIZATION)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).replace(JWT_PREFIX, ""));

    let authentication = match token {
        None => Authentication(None),
        Some(token) => match state.jwt_provider.get_authentication(&token).await {
            Ok(principal) => Authentication(Some(principal)),
            Err(error) => {
                tracing::error!("Jwt Provider: {error}");
                return StatusCode::UNAUTHORIZED.into_response();
            }
        },
    };
    request.extensions_mut().insert(authentication);
    next.run(request).await
}
