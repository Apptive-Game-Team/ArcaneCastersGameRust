//! Port of `J/bot/llm/LlmCallFailure.java`.

/// One provider call that produced no usable answer.
///
/// `status` is the HTTP status, or 0 when the call never got one (missing key, timeout,
/// connection error, unparseable body). `retry_after_millis` is the 429 Retry-After, or -1.
/// The message must never contain the API key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmCallFailure {
    message: String,
    status: i32,
    retry_after_millis: i64,
    provider_message: Option<String>,
}

impl LlmCallFailure {
    pub fn new(message: impl Into<String>) -> Self {
        Self::with_status(message, 0, -1)
    }

    pub fn with_status(message: impl Into<String>, status: i32, retry_after_millis: i64) -> Self {
        Self::with_provider_message(message, status, retry_after_millis, None)
    }

    /// `provider_message` is the error text the provider itself returned, or `None`.
    pub fn with_provider_message(
        message: impl Into<String>,
        status: i32,
        retry_after_millis: i64,
        provider_message: Option<String>,
    ) -> Self {
        Self {
            message: message.into(),
            status,
            retry_after_millis,
            provider_message,
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn provider_message(&self) -> Option<&str> {
        self.provider_message.as_deref()
    }

    pub fn status(&self) -> i32 {
        self.status
    }

    pub fn retry_after_millis(&self) -> i64 {
        self.retry_after_millis
    }
}

impl std::fmt::Display for LlmCallFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for LlmCallFailure {}
