//! Error responses, after `GlobalExceptionHandler`.
//!
//! Java answers every error with a plain text body (`text/plain;charset=UTF-8`):
//! - `IllegalArgumentException` -> 400 with the exception message,
//! - `AuthorizationDeniedException` (a failed `@PreAuthorize`) -> 401 `error.unauthorized`,
//! - `MethodArgumentNotValidException` -> 400 `error.invalid.request`,
//! - any other exception -> 500 `error.internal`. That catch-all also takes Spring's own
//!   errors: an unreadable JSON body, a missing `@RequestParam`, a path variable that is not a
//!   number, an unmapped path and an unsupported method all answer 500, not 400/404/405.

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;

use crate::service::localization_service::{Locale, get_message};

pub const TEXT_PLAIN_UTF8: &str = "text/plain;charset=UTF-8";

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// `IllegalArgumentException`: 400 with this message as the body.
    #[error("{0}")]
    IllegalArgument(String),
    /// `AuthorizationDeniedException`: 401 `error.unauthorized`.
    #[error("Access Denied")]
    AuthorizationDenied,
    /// `MethodArgumentNotValidException`: 400 `error.invalid.request`.
    #[error("Validation failed")]
    InvalidRequest,
    /// Anything else: 500 `error.internal`.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
    /// A route the session track has not filled in yet.
    #[error("Not implemented")]
    NotImplemented,
}

impl AppError {
    pub fn internal(message: impl std::fmt::Display) -> AppError {
        AppError::Internal(anyhow::anyhow!("{message}"))
    }

    /// The response Java's handler would write, in `locale`.
    pub fn into_response_for(self, locale: Locale) -> Response {
        match self {
            AppError::IllegalArgument(message) => {
                tracing::trace!("{message}");
                text(StatusCode::BAD_REQUEST, message)
            }
            AppError::AuthorizationDenied => {
                tracing::trace!("Access Denied");
                text(
                    StatusCode::UNAUTHORIZED,
                    get_message("error.unauthorized", locale),
                )
            }
            AppError::InvalidRequest => text(
                StatusCode::BAD_REQUEST,
                get_message("error.invalid.request", locale),
            ),
            AppError::Internal(error) => {
                tracing::error!("[ERROR] {error:#}");
                text(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    get_message("error.internal", locale),
                )
            }
            AppError::NotImplemented => {
                text(StatusCode::NOT_IMPLEMENTED, "Not implemented".to_string())
            }
        }
    }
}

pub fn text(status: StatusCode, body: String) -> Response {
    (status, [(CONTENT_TYPE, TEXT_PLAIN_UTF8)], body).into_response()
}

/// `@RequestBody` binding: a body Jackson cannot read is an internal error in Java (the
/// catch-all handler takes `HttpMessageNotReadableException`).
pub fn read_json_body<T: DeserializeOwned>(body: &[u8]) -> Result<T, AppError> {
    serde_json::from_slice(body)
        .map_err(|error| AppError::internal(format!("JSON parse error: {error}")))
}

/// `@PathVariable long`: a value that is not a number is an internal error in Java.
pub fn parse_path_long(name: &str, value: &str) -> Result<i64, AppError> {
    value.parse::<i64>().map_err(|_| {
        AppError::internal(format!(
            "Method parameter '{name}': Failed to convert value of type 'java.lang.String' to required type 'long'; For input string: \"{value}\""
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn shapes_responses_like_the_java_handler() {
        let response = AppError::AuthorizationDenied.into_response_for(Locale::English);
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()[CONTENT_TYPE], TEXT_PLAIN_UTF8);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(&body[..], b"Unauthorized.");

        let response =
            AppError::IllegalArgument("bad side".into()).into_response_for(Locale::Korean);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(&body[..], b"bad side");

        let response = AppError::internal("boom").into_response_for(Locale::Korean);
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(
            std::str::from_utf8(&body).unwrap(),
            "서버 내부 오류가 발생했습니다."
        );
    }
}
