//! Port of `J/bot/llm/LlmApiKeyProvider.java`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use tracing::debug;

use super::llm_api_key_repository::LlmApiKeyRepository;
use super::llm_call_failure::LlmCallFailure;
use super::llm_key_cipher::LlmKeyCipher;
use super::llm_key_unavailability_recorder::LlmKeyUnavailabilityRecorder;
use super::{MillisClock, system_clock};

pub const CACHE_MILLIS: i64 = 60_000;

/// Hands out decrypted provider API keys, cached for [`CACHE_MILLIS`] so a match full of LLM bots
/// does not read the database on every request. A missing or undecryptable key is cached too,
/// for the same time, so a broken row costs one read a minute rather than one per request. A key
/// whose row is marked unavailable counts as missing, so the persona plays with the rule brain
/// without calling the provider. A key that cannot be decrypted is also recorded as unavailable.
///
/// Called from the LLM request pool, never from the bot executor or the game loop.
pub struct LlmApiKeyProvider {
    repository: Arc<dyn LlmApiKeyRepository>,
    cipher: LlmKeyCipher,
    recorder: Arc<LlmKeyUnavailabilityRecorder>,
    clock: MillisClock,
    cache: Mutex<HashMap<BotBrainType, CachedKey>>,
}

impl LlmApiKeyProvider {
    pub fn new(
        repository: Arc<dyn LlmApiKeyRepository>,
        cipher: LlmKeyCipher,
        recorder: Arc<LlmKeyUnavailabilityRecorder>,
    ) -> Self {
        Self::with_clock(repository, cipher, recorder, system_clock())
    }

    pub fn with_clock(
        repository: Arc<dyn LlmApiKeyRepository>,
        cipher: LlmKeyCipher,
        recorder: Arc<LlmKeyUnavailabilityRecorder>,
        clock: MillisClock,
    ) -> Self {
        Self {
            repository,
            cipher,
            recorder,
            clock,
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn is_configured(&self) -> bool {
        self.cipher.is_configured()
    }

    /// The plaintext key for the provider, or a failure that names what is wrong without the key.
    pub fn require_key(&self, provider: BotBrainType) -> Result<String, LlmCallFailure> {
        let now = (self.clock)();
        let cached = self
            .lock_cache()
            .get(&provider)
            .filter(|cached| now < cached.expires_at_millis)
            .cloned();
        // The row is read outside the lock: two threads may both read it once when the entry has
        // just expired, as two Java threads do between ConcurrentHashMap.get and put.
        let cached = match cached {
            Some(cached) => cached,
            None => {
                let loaded = self.load(provider, now);
                self.lock_cache().insert(provider, loaded.clone());
                loaded
            }
        };
        match cached.key {
            Some(key) => Ok(key),
            None => Err(LlmCallFailure::new(cached.problem.unwrap_or_default())),
        }
    }

    /// Forgets the cached key, so the next request reads the row again and sees what was just
    /// recorded.
    pub fn invalidate(&self, provider: BotBrainType) {
        self.lock_cache().remove(&provider);
    }

    fn lock_cache(&self) -> std::sync::MutexGuard<'_, HashMap<BotBrainType, CachedKey>> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn load(&self, provider: BotBrainType, now: i64) -> CachedKey {
        let expires_at = now + CACHE_MILLIS;
        if !self.cipher.is_configured() {
            return CachedKey::problem("LLM_KEY_SECRET is blank.", expires_at);
        }
        let stored = match self.repository.find_stored_key(provider.name()) {
            Ok(stored) => stored,
            Err(error) => {
                // A database error: do not cache it as long as a real answer, retry on the next
                // request.
                debug!(
                    "[LlmApiKeyProvider] Reading the {} key failed: {}",
                    provider, error
                );
                return CachedKey::problem(
                    format!("Reading the {provider} key failed: DatabaseError"),
                    now,
                );
            }
        };
        let Some(stored) = stored else {
            return CachedKey::problem(format!("No API key is stored for {provider}."), expires_at);
        };
        if stored.unavailable {
            return CachedKey::problem(
                format!(
                    "The {provider} key is marked unavailable: {}",
                    stored.unavailable_reason.as_deref().unwrap_or("null")
                ),
                expires_at,
            );
        }
        match self.cipher.decrypt(provider.name(), &stored.encrypted_key) {
            Ok(key) => CachedKey {
                key: Some(key),
                problem: None,
                expires_at_millis: expires_at,
            },
            Err(error) => {
                self.recorder.record_decrypt_failure(provider);
                CachedKey::problem(error.0, expires_at)
            }
        }
    }
}

#[derive(Clone)]
struct CachedKey {
    key: Option<String>,
    problem: Option<String>,
    expires_at_millis: i64,
}

impl CachedKey {
    fn problem(problem: impl Into<String>, expires_at_millis: i64) -> Self {
        Self {
            key: None,
            problem: Some(problem.into()),
            expires_at_millis,
        }
    }
}

impl std::fmt::Debug for CachedKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CachedKey")
            .field(
                "key",
                &if self.key.is_some() {
                    "<set>"
                } else {
                    "<none>"
                },
            )
            .field("problem", &self.problem)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_api_key_repository::StoredKey;
    use crate::bot::llm::llm_bot_properties::LlmBotProperties;
    use crate::bot::llm::llm_key_unavailability_recorder::{
        DECRYPT_FAILURE_REASON, INVALID_KEY_MINUTES,
    };
    use crate::bot::llm::test_support::{FakeRepository, ManualClock};

    struct Fixture {
        repository: Arc<FakeRepository>,
        cipher: LlmKeyCipher,
        clock: ManualClock,
        provider: LlmApiKeyProvider,
    }

    fn fixture() -> Fixture {
        let repository = Arc::new(FakeRepository::default());
        let cipher = LlmKeyCipher::new("test-secret");
        let clock = ManualClock::new(0);
        // The recorder writes through the same fake, so what it records shows up in `marks`.
        let recorder = Arc::new(LlmKeyUnavailabilityRecorder::with_clock(
            repository.clone(),
            &LlmBotProperties::defaults(),
            clock.clock(),
        ));
        let provider = LlmApiKeyProvider::with_clock(
            repository.clone(),
            cipher.clone(),
            recorder,
            clock.clock(),
        );
        Fixture {
            repository,
            cipher,
            clock,
            provider,
        }
    }

    fn stored(encrypted: String) -> Option<StoredKey> {
        Some(StoredKey {
            encrypted_key: encrypted,
            unavailable: false,
            unavailable_reason: None,
        })
    }

    fn encrypt(fixture: &Fixture, provider: &str, key: &str) -> String {
        fixture.cipher.encrypt(provider, key).expect("encrypts")
    }

    #[test]
    fn decrypts_and_caches_the_key_for_a_minute() {
        let fixture = fixture();
        fixture
            .repository
            .set_row("JEV", stored(encrypt(&fixture, "JEV", "sk-jev")));

        assert_eq!(
            fixture.provider.require_key(BotBrainType::Jev).as_deref(),
            Ok("sk-jev")
        );
        fixture.clock.set(CACHE_MILLIS - 1);
        assert_eq!(
            fixture.provider.require_key(BotBrainType::Jev).as_deref(),
            Ok("sk-jev")
        );
        assert_eq!(fixture.repository.reads("JEV"), 1);

        fixture.clock.set(CACHE_MILLIS);
        let _ = fixture.provider.require_key(BotBrainType::Jev);
        assert_eq!(fixture.repository.reads("JEV"), 2);
    }

    #[test]
    fn a_missing_key_is_a_failure_that_names_the_provider() {
        let fixture = fixture();
        fixture.repository.set_row("OPENROUTER", None);

        let failure = fixture
            .provider
            .require_key(BotBrainType::Openrouter)
            .expect_err("no key");

        assert!(failure.message().contains("OPENROUTER"));
    }

    #[test]
    fn a_key_encrypted_for_another_provider_is_a_failure_without_the_key() {
        let fixture = fixture();
        fixture
            .repository
            .set_row("OPENROUTER", stored(encrypt(&fixture, "JEV", "sk-jev")));

        let failure = fixture
            .provider
            .require_key(BotBrainType::Openrouter)
            .expect_err("wrong provider");

        assert!(!failure.message().contains("sk-jev"));
    }

    #[test]
    fn a_key_marked_unavailable_counts_as_missing_and_is_not_decrypted() {
        let fixture = fixture();
        fixture.repository.set_row(
            "JEV",
            Some(StoredKey {
                encrypted_key: "not-even-ciphertext".to_string(),
                unavailable: true,
                unavailable_reason: Some("HTTP 402: balance empty".to_string()),
            }),
        );

        let failure = fixture
            .provider
            .require_key(BotBrainType::Jev)
            .expect_err("unavailable");

        assert!(failure.message().contains("unavailable"));
        assert!(failure.message().contains("HTTP 402"));
        assert!(
            fixture.repository.marks().is_empty(),
            "no decrypt failure is recorded"
        );
    }

    #[test]
    fn invalidate_makes_the_next_request_read_the_row_again() {
        let fixture = fixture();
        fixture
            .repository
            .set_row("JEV", stored(encrypt(&fixture, "JEV", "sk-jev")));
        let _ = fixture.provider.require_key(BotBrainType::Jev);

        fixture.provider.invalidate(BotBrainType::Jev);
        fixture.repository.set_row(
            "JEV",
            Some(StoredKey {
                encrypted_key: "x".to_string(),
                unavailable: true,
                unavailable_reason: Some("HTTP 401: key rejected".to_string()),
            }),
        );

        assert!(fixture.provider.require_key(BotBrainType::Jev).is_err());
    }

    #[test]
    fn an_undecryptable_key_is_recorded_as_unavailable() {
        let fixture = fixture();
        fixture
            .repository
            .set_row("JEV", stored("v1:garbage".to_string()));

        assert!(fixture.provider.require_key(BotBrainType::Jev).is_err());
        assert_eq!(
            fixture.repository.marks(),
            [(
                "JEV".to_string(),
                INVALID_KEY_MINUTES,
                DECRYPT_FAILURE_REASON.to_string()
            )]
        );
    }

    #[test]
    fn a_database_error_is_retried_on_the_next_request() {
        let fixture = fixture();
        fixture.repository.fail_reads();

        assert!(fixture.provider.require_key(BotBrainType::Jev).is_err());
        assert!(fixture.provider.require_key(BotBrainType::Jev).is_err());

        assert_eq!(fixture.repository.reads("JEV"), 2);
    }
}
