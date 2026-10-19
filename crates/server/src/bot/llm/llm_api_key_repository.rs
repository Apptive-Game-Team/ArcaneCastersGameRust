//! The contract of `J/bot/llm/LlmApiKeyRepository.java`. The SQL lives with the database
//! integration; this module only names the two calls the LLM brain makes.
//!
//! Java's statements, which an implementation must reproduce (every time comparison happens in
//! SQL against `CURRENT_TIMESTAMP`: the columns are `timestamp without time zone` and the servers
//! may run in different time zones):
//!
//! ```sql
//! SELECT encrypted_key,
//!        (unavailable_until IS NOT NULL AND unavailable_until > CURRENT_TIMESTAMP) AS unavailable,
//!        unavailable_reason
//! FROM llm_api_keys
//! WHERE provider = :provider;
//!
//! UPDATE llm_api_keys
//! SET unavailable_until = CURRENT_TIMESTAMP + CAST(:minutes AS INTEGER) * INTERVAL '1' MINUTE,
//!     unavailable_reason = :reason
//! WHERE provider = :provider;
//! ```

/// A stored key row. `unavailable` is true while `unavailable_until` is in the future.
#[derive(Clone, PartialEq, Eq)]
pub struct StoredKey {
    pub encrypted_key: String,
    pub unavailable: bool,
    pub unavailable_reason: Option<String>,
}

// The ciphertext is not the key, but it has no business in a log line either.
impl std::fmt::Debug for StoredKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StoredKey")
            .field("encrypted_key", &"<set>")
            .field("unavailable", &self.unavailable)
            .field("unavailable_reason", &self.unavailable_reason)
            .finish()
    }
}

/// Reads the encrypted provider API keys the admin server writes to `llm_api_keys`, and writes
/// `unavailable_until` and `unavailable_reason` when a provider rejects a key.
///
/// Called only from the LLM request pool, never from the bot executor or the game loop, so an
/// implementation may block. An `Err` is a database failure; its text is logged at DEBUG or WARN
/// and must not contain credentials.
pub trait LlmApiKeyRepository: Send + Sync {
    /// The row of `provider` (`JEV`, `OPENROUTER`), or `None` when there is none.
    fn find_stored_key(&self, provider: &str) -> Result<Option<StoredKey>, String>;

    /// Marks the provider's key unavailable for `minutes` from now; returns the rows changed.
    fn mark_unavailable(&self, provider: &str, minutes: i64, reason: &str) -> Result<u64, String>;
}

/// `J/bot/llm/LlmApiKeyRepository.java` over the server's store, which runs the SQL in
/// `ac_data::bot::llm_api_key_repository`.
pub struct GameStoreLlmApiKeyRepository(pub std::sync::Arc<dyn crate::store::GameStore>);

impl LlmApiKeyRepository for GameStoreLlmApiKeyRepository {
    fn find_stored_key(&self, provider: &str) -> Result<Option<StoredKey>, String> {
        self.0
            .find_llm_stored_key(provider)
            .map(|stored| {
                stored.map(|stored| StoredKey {
                    encrypted_key: stored.encrypted_key,
                    unavailable: stored.unavailable,
                    unavailable_reason: stored.unavailable_reason,
                })
            })
            .map_err(|error| error.to_string())
    }

    fn mark_unavailable(&self, provider: &str, minutes: i64, reason: &str) -> Result<u64, String> {
        self.0
            .mark_llm_key_unavailable(provider, minutes, reason)
            .map_err(|error| error.to_string())
    }
}
