//! Port of `J/bot/llm`: bot personas whose brain is an LLM provider.
//!
//! Wiring, in the order the server builds it:
//!
//! 1. [`llm_bot_properties::LlmBotProperties`] is `AppConfig::bot_llm`.
//! 2. An [`llm_api_key_repository::LlmApiKeyRepository`] over the database, then
//!    [`llm_key_unavailability_recorder::LlmKeyUnavailabilityRecorder::new`] and
//!    [`llm_api_key_provider::LlmApiKeyProvider::new`] with
//!    `LlmKeyCipher::new(properties.key_secret())`.
//! 3. [`bot_decision_source_factory::BotDecisionSourceFactory::new`] with a handle to the
//!    server's multi-threaded tokio runtime; `create` for each bot persona, given the rule brain
//!    built for it.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub mod bot_decision_source_factory;
pub mod jev_provider_client;
pub mod llm_answer;
pub mod llm_api_key_provider;
pub mod llm_api_key_repository;
pub mod llm_bot_properties;
pub mod llm_call_failure;
pub mod llm_candidate_builder;
pub mod llm_candidates;
pub mod llm_decision_source;
pub mod llm_executor;
pub mod llm_http_client;
pub mod llm_json;
pub mod llm_key_cipher;
pub mod llm_key_unavailability_recorder;
pub mod llm_provider_client;
pub mod llm_provider_health;
pub mod magic_descriptions;
pub mod open_router_provider_client;
pub mod stance_decision_source;
pub mod unit_guide;

#[cfg(test)]
pub(crate) mod test_support;

/// Wall-clock milliseconds, Java's `LongSupplier clock` (`System::currentTimeMillis` in
/// production).
pub type MillisClock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// `System::currentTimeMillis`.
pub fn system_clock() -> MillisClock {
    Arc::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or(0)
    })
}
