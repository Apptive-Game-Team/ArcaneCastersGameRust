//! Port of `J/local/LocalStartupException.java`.

/// A startup failure whose message is fit for the `error` line: a sentence a person reading the
/// client's log can act on, never a stack trace.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LocalStartupException(pub String);

impl LocalStartupException {
    pub fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }
}
