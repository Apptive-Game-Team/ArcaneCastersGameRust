use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("database error: {0}")]
    Sql(#[from] sqlx::Error),
    /// Mirrors Java's `IllegalArgumentException` on a missing row or a rejected input.
    #[error("{0}")]
    InvalidArgument(String),
    #[error("invalid database configuration: {0}")]
    Config(String),
}

pub type DataResult<T> = Result<T, DataError>;
