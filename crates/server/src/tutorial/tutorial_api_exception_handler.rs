use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct TutorialError {
    pub status: StatusCode,
    pub message: String,
}

pub fn error(status: StatusCode, message: &str) -> TutorialError {
    TutorialError {
        status,
        message: message.to_string(),
    }
}

impl IntoResponse for TutorialError {
    fn into_response(self) -> Response {
        (
            self.status,
            axum::Json(serde_json::json!({"message": self.message})),
        )
            .into_response()
    }
}
