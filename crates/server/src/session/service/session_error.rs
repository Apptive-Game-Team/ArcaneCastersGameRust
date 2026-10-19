//! Why a session could not be created: Java's exceptions out of `SessionService.createSession`.

use ac_data::DataError;

use crate::exception::global_exception_handler::AppError;

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// `IllegalArgumentException`: 400 with the message.
    #[error("{0}")]
    IllegalArgument(String),
    /// Any other exception: 500.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl SessionError {
    pub fn internal(message: impl std::fmt::Display) -> Self {
        SessionError::Internal(anyhow::anyhow!("{message}"))
    }
}

impl From<DataError> for SessionError {
    fn from(error: DataError) -> Self {
        match error {
            DataError::InvalidArgument(message) => SessionError::IllegalArgument(message),
            other => SessionError::Internal(other.into()),
        }
    }
}

impl From<SessionError> for AppError {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::IllegalArgument(message) => AppError::IllegalArgument(message),
            SessionError::Internal(error) => AppError::Internal(error),
        }
    }
}
