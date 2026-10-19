//! Request authorization, after `WebSecurityConfig` and `@PreAuthorize`.
//!
//! Two layers, as in Java:
//! 1. The filter chain: every path outside [`PERMIT_ALL`] needs an authenticated caller.
//!    Without one, Spring's default entry point answers 403 with an empty body.
//! 2. Method security: each route checks its authorities through [`pre_authorize`]. A caller
//!    without them, or an anonymous caller on a `permitAll` path, gets
//!    `AuthorizationDeniedException`, which the exception handler turns into 401.

use axum::extract::{FromRequestParts, Request};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::auth::domain::principal_details::PrincipalDetails;
use crate::exception::global_exception_handler::AppError;
use crate::service::localization_service::Locale;

pub const WORDONLINE_SERVER: &str = "WORDONLINE_SERVER";
pub const WORDONLINE_CICD: &str = "WORDONLINE_CICD";
pub const SUPER_ADMIN: &str = "SUPER_ADMIN";
pub const WORDONLINE_ADMIN: &str = "WORDONLINE_ADMIN";

/// `hasAnyAuthority('SUPER_ADMIN', 'WORDONLINE_ADMIN')`.
pub const ADMINS: [&str; 2] = [SUPER_ADMIN, WORDONLINE_ADMIN];

/// The `requestMatchers(...).permitAll()` list. `/**` matches the prefix itself and anything
/// below it.
pub const PERMIT_ALL: [&str; 8] = [
    "/healthcheck",
    "/api/server/**",
    "/api/admin/invalidate",
    "/api/users",
    "/api/users/login",
    "/sessions/**",
    "/api/debug/**",
    "/ws",
];

pub fn is_permit_all(path: &str) -> bool {
    PERMIT_ALL
        .iter()
        .any(|pattern| match pattern.strip_suffix("/**") {
            Some(prefix) => {
                path == prefix
                    || path
                        .strip_prefix(prefix)
                        .is_some_and(|rest| rest.starts_with('/'))
            }
            None => path == *pattern,
        })
}

/// The security context of one request; `None` is the anonymous caller.
#[derive(Debug, Clone, Default)]
pub struct Authentication(pub Option<PrincipalDetails>);

/// `.anyRequest().authenticated()`.
pub async fn authorize_http_requests(request: Request, next: Next) -> Response {
    let authenticated = request
        .extensions()
        .get::<Authentication>()
        .is_some_and(|authentication| authentication.0.is_some());
    if !authenticated && !is_permit_all(request.uri().path()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

/// What a handler knows about its caller: the principal (if any) and the response locale.
#[derive(Debug, Clone, Default)]
pub struct RequestContext {
    pub principal: Option<PrincipalDetails>,
    pub locale: Locale,
}

impl RequestContext {
    /// `@AuthenticationPrincipal PrincipalDetails` on a route that passed [`pre_authorize`].
    pub fn principal(&self) -> Result<&PrincipalDetails, AppError> {
        self.principal.as_ref().ok_or(AppError::AuthorizationDenied)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for RequestContext {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let principal = parts
            .extensions
            .get::<Authentication>()
            .and_then(|authentication| authentication.0.clone());
        let locale = Locale::from_request_parts(parts, state).await?;
        Ok(RequestContext { principal, locale })
    }
}

/// `@PreAuthorize("hasAnyAuthority(...)")`.
pub fn pre_authorize(context: &RequestContext, authorities: &[&str]) -> Result<(), AppError> {
    match &context.principal {
        Some(principal) if principal.has_any_authority(authorities) => Ok(()),
        _ => Err(AppError::AuthorizationDenied),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permit_all_matches_like_spring_path_patterns() {
        assert!(is_permit_all("/healthcheck"));
        assert!(is_permit_all("/api/server"));
        assert!(is_permit_all("/api/server/game-sessions/abc/active"));
        assert!(is_permit_all("/api/debug/magics"));
        assert!(is_permit_all("/ws"));
        assert!(!is_permit_all("/ws/"));
        assert!(!is_permit_all("/api/serverx"));
        assert!(!is_permit_all("/api/admin/bots"));
        assert!(!is_permit_all("/api/dev/playgrounds/p/magics"));
    }

    #[test]
    fn pre_authorize_denies_anonymous_and_missing_authorities() {
        let anonymous = RequestContext::default();
        assert!(pre_authorize(&anonymous, &[WORDONLINE_SERVER]).is_err());
        let admin = RequestContext {
            principal: Some(PrincipalDetails::new(
                Some(1),
                vec![WORDONLINE_ADMIN.into()],
            )),
            locale: Locale::Korean,
        };
        assert!(pre_authorize(&admin, &ADMINS).is_ok());
        assert!(pre_authorize(&admin, &[WORDONLINE_SERVER]).is_err());
    }
}
