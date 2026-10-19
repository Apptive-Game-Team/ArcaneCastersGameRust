//! Port of `J/bot/llm/LlmKeyUnavailabilityRecorder.java`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use tracing::warn;

use super::llm_api_key_repository::LlmApiKeyRepository;
use super::llm_bot_properties::{LlmBotProperties, java_trim};
use super::llm_call_failure::LlmCallFailure;
use super::{MillisClock, system_clock};

pub const MIN_WRITE_INTERVAL_MILLIS: i64 = 60_000;
/// `Duration.ofDays(30).toMinutes()`.
pub const INVALID_KEY_MINUTES: i64 = 30 * 24 * 60;
pub const PROVIDER_MESSAGE_MAX_LENGTH: usize = 150;
pub const DECRYPT_FAILURE_REASON: &str =
    "stored key cannot be decrypted with this server's LLM_KEY_SECRET";

/// Writes `unavailable_until` and `unavailable_reason` on a provider's `llm_api_keys` row when
/// the provider rejects the key (HTTP 401, 402, 403) or the stored key cannot be decrypted. The
/// lobby and the admin read those columns to stop matching bots whose provider cannot answer.
///
/// Runs on the LLM request thread. It writes at most once per provider per
/// [`MIN_WRITE_INTERVAL_MILLIS`], so a match full of bots hitting the same bad key does not hit
/// the database once each, and a database failure is logged at WARN and never escapes. 429, 5xx
/// and timeouts are transient and are not recorded.
pub struct LlmKeyUnavailabilityRecorder {
    repository: Arc<dyn LlmApiKeyRepository>,
    unavailable_minutes: i64,
    clock: MillisClock,
    next_write_at_millis: Mutex<HashMap<BotBrainType, i64>>,
}

impl LlmKeyUnavailabilityRecorder {
    pub fn new(repository: Arc<dyn LlmApiKeyRepository>, properties: &LlmBotProperties) -> Self {
        Self::with_clock(repository, properties, system_clock())
    }

    pub fn with_clock(
        repository: Arc<dyn LlmApiKeyRepository>,
        properties: &LlmBotProperties,
        clock: MillisClock,
    ) -> Self {
        Self {
            repository,
            unavailable_minutes: properties.unavailable_minutes as i64,
            clock,
            next_write_at_millis: Mutex::new(HashMap::new()),
        }
    }

    /// Records a provider failure when its status says the key is rejected; any other failure is
    /// ignored.
    pub fn record_failure(&self, provider: BotBrainType, failure: &LlmCallFailure) {
        match failure.status() {
            401 => self.write(provider, INVALID_KEY_MINUTES, "HTTP 401: key rejected"),
            402 => self.write(
                provider,
                self.unavailable_minutes,
                "HTTP 402: balance empty",
            ),
            403 => self.write(
                provider,
                self.unavailable_minutes,
                &format!(
                    "HTTP 403: {}",
                    truncate(failure.provider_message(), PROVIDER_MESSAGE_MAX_LENGTH)
                ),
            ),
            _ => {}
        }
    }

    pub fn record_decrypt_failure(&self, provider: BotBrainType) {
        self.write(provider, INVALID_KEY_MINUTES, DECRYPT_FAILURE_REASON);
    }

    fn write(&self, provider: BotBrainType, minutes: i64, reason: &str) {
        let now = (self.clock)();
        // The slot is taken before the write, so a failing database is retried once a minute too.
        if !self.take_write_slot(provider, now) {
            return;
        }
        match self
            .repository
            .mark_unavailable(provider.name(), minutes, reason)
        {
            Ok(rows) => warn!(
                "[LlmBot {}] Key marked unavailable for {} minutes ({}); rows updated: {}",
                provider, minutes, reason, rows
            ),
            Err(_) => warn!(
                "[LlmBot {}] Could not record that the key is unavailable: DatabaseError",
                provider
            ),
        }
    }

    fn take_write_slot(&self, provider: BotBrainType, now: i64) -> bool {
        let mut next_write_at = self
            .next_write_at_millis
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if next_write_at.get(&provider).is_some_and(|&next| now < next) {
            return false;
        }
        next_write_at.insert(provider, now + MIN_WRITE_INTERVAL_MILLIS);
        true
    }
}

/// The provider's message on one line, at most `max_length` characters, or `no message`.
fn truncate(message: Option<&str>, max_length: usize) -> String {
    let Some(message) = message.filter(|message| !message.trim().is_empty()) else {
        return "no message".to_string();
    };
    // message.replaceAll("\\p{Cntrl}+", " ").trim()
    let mut one_line = String::with_capacity(message.len());
    let mut in_control_run = false;
    for character in message.chars() {
        if character.is_ascii_control() {
            if !in_control_run {
                one_line.push(' ');
            }
            in_control_run = true;
        } else {
            one_line.push(character);
            in_control_run = false;
        }
    }
    java_trim(&one_line).chars().take(max_length).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_bot_properties::LlmBotPropertyValues;
    use crate::bot::llm::llm_provider_health::LlmProviderHealth;
    use crate::bot::llm::test_support::{FakeRepository, ManualClock};

    const THIRTY_DAYS_IN_MINUTES: i64 = 43_200;

    struct Fixture {
        repository: Arc<FakeRepository>,
        clock: ManualClock,
        recorder: LlmKeyUnavailabilityRecorder,
    }

    fn fixture() -> Fixture {
        let repository = Arc::new(FakeRepository::default());
        let clock = ManualClock::new(1_000_000);
        let properties = LlmBotProperties::new(LlmBotPropertyValues {
            unavailable_minutes: Some(90),
            ..LlmBotPropertyValues::default()
        });
        let recorder = LlmKeyUnavailabilityRecorder::with_clock(
            repository.clone(),
            &properties,
            clock.clock(),
        );
        Fixture {
            repository,
            clock,
            recorder,
        }
    }

    fn rejected(status: i32) -> LlmCallFailure {
        LlmCallFailure::with_status("x", status, -1)
    }

    #[test]
    fn a_401_keeps_the_key_unavailable_for_thirty_days() {
        let fixture = fixture();

        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected(401));

        assert_eq!(
            fixture.repository.marks(),
            [(
                "JEV".to_string(),
                THIRTY_DAYS_IN_MINUTES,
                "HTTP 401: key rejected".to_string()
            )]
        );
    }

    #[test]
    fn a_402_uses_the_configured_minutes() {
        let fixture = fixture();

        fixture
            .recorder
            .record_failure(BotBrainType::Openrouter, &rejected(402));

        assert_eq!(
            fixture.repository.marks(),
            [(
                "OPENROUTER".to_string(),
                90,
                "HTTP 402: balance empty".to_string()
            )]
        );
    }

    #[test]
    fn a_403_uses_the_configured_minutes_and_the_truncated_provider_message() {
        let fixture = fixture();
        let long_message = format!("Key limit exceeded (total limit) {}", "x".repeat(300));

        fixture.recorder.record_failure(
            BotBrainType::Openrouter,
            &LlmCallFailure::with_provider_message("x", 403, -1, Some(long_message)),
        );

        let marks = fixture.repository.marks();
        assert_eq!(marks.len(), 1);
        let (provider, minutes, reason) = &marks[0];
        assert_eq!(provider, "OPENROUTER");
        assert_eq!(*minutes, 90);
        assert!(reason.starts_with("HTTP 403: Key limit exceeded (total limit)"));
        assert_eq!(reason.chars().count(), "HTTP 403: ".len() + 150);
    }

    #[test]
    fn a_403_message_is_put_on_one_line() {
        let fixture = fixture();

        fixture.recorder.record_failure(
            BotBrainType::Openrouter,
            &LlmCallFailure::with_provider_message(
                "x",
                403,
                -1,
                Some("\n Key\r\n\tlimit \u{7}".to_string()),
            ),
        );

        assert_eq!(fixture.repository.marks()[0].2, "HTTP 403: Key limit");
    }

    #[test]
    fn transient_failures_are_not_recorded() {
        let fixture = fixture();
        for status in [0, 400, 404, 429, 500, 502, 503] {
            fixture.recorder.record_failure(
                BotBrainType::Jev,
                &LlmCallFailure::with_status("x", status, 5_000),
            );
        }

        assert!(fixture.repository.marks().is_empty());
    }

    #[test]
    fn an_undecryptable_key_keeps_the_key_unavailable_for_thirty_days() {
        let fixture = fixture();

        fixture.recorder.record_decrypt_failure(BotBrainType::Jev);

        assert_eq!(
            fixture.repository.marks(),
            [(
                "JEV".to_string(),
                THIRTY_DAYS_IN_MINUTES,
                "stored key cannot be decrypted with this server's LLM_KEY_SECRET".to_string()
            )]
        );
    }

    #[test]
    fn writes_at_most_once_per_provider_per_minute() {
        let fixture = fixture();
        let rejected = rejected(402);
        let count = |provider: &str| {
            fixture
                .repository
                .marks()
                .iter()
                .filter(|(name, _, _)| name == provider)
                .count()
        };

        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        fixture.clock.advance(59_999);
        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        fixture
            .recorder
            .record_failure(BotBrainType::Openrouter, &rejected);
        assert_eq!(count("JEV"), 1);
        assert_eq!(count("OPENROUTER"), 1);

        fixture.clock.advance(1);
        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        assert_eq!(count("JEV"), 2);
    }

    #[test]
    fn a_database_failure_does_not_escape_and_is_retried_after_a_minute() {
        let fixture = fixture();
        fixture.repository.fail_writes();
        let rejected = rejected(401);

        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        assert_eq!(fixture.repository.mark_attempts(), 1);

        fixture.clock.advance(60_000);
        fixture
            .recorder
            .record_failure(BotBrainType::Jev, &rejected);
        assert_eq!(fixture.repository.mark_attempts(), 2);
    }

    #[test]
    fn health_hands_only_key_rejections_to_the_listener() {
        let fixture = fixture();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = heard.clone();
        let health = LlmProviderHealth::with_listener(
            BotBrainType::Jev,
            fixture.clock.clock(),
            Box::new(move |failure: &LlmCallFailure| {
                sink.lock().expect("test lock").push(failure.status())
            }),
        );

        for status in [401, 402, 403, 429, 500, 0] {
            health.record_failure(&rejected(status));
        }

        assert_eq!(*heard.lock().expect("test lock"), [401, 402, 403]);
    }

    #[test]
    fn health_survives_a_listener_that_throws() {
        let fixture = fixture();
        let health = LlmProviderHealth::with_listener(
            BotBrainType::Jev,
            fixture.clock.clock(),
            Box::new(|_: &LlmCallFailure| panic!("boom")),
        );

        health.record_failure(&rejected(401));

        assert_eq!(health.consecutive_failures(), 1);
    }
}
