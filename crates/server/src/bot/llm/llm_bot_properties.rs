//! Port of `J/bot/llm/LlmBotProperties.java` (`bot.llm.*` in `application.yml`).

use crate::config::property_source::{ConfigError, PropertySource};

pub const JEV_MODE_PLAY: &str = "PLAY";
pub const JEV_MODE_STANCE: &str = "STANCE";
pub const JEV_MODE_CARD: &str = "CARD";
pub const DEFAULT_TIMEOUT_MS: i32 = 4_000;
pub const DEFAULT_MIN_INTERVAL_MS: i32 = 1_500;
pub const DEFAULT_JEV_MIN_INTERVAL_MS: i32 = 500;
pub const DEFAULT_POOL_SIZE: i32 = 4;
pub const DEFAULT_UNAVAILABLE_MINUTES: i32 = 60;
pub const DEFAULT_JEV_URL: &str = "https://api.typesafe.ai/v1/systemone";
pub const DEFAULT_JEV_MODEL: &str = "jev-latest";
pub const DEFAULT_OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
pub const DEFAULT_OPENROUTER_MODEL: &str = "openrouter/auto";

/// Settings for bot personas whose brain is an LLM provider.
///
/// `key_secret` is the `LLM_KEY_SECRET` that the admin server encrypts the provider API keys
/// with. Blank means no key can be read, and every LLM persona plays with the rule brain.
/// `unavailable_minutes` is how long a key stays unavailable after HTTP 402 or 403.
/// `min_interval_ms` spaces one bot's OpenRouter requests; `jev_min_interval_ms` spaces its jev
/// requests, which answer in about 0.2 seconds and so can be asked far more often. `jev_mode` is
/// `PLAY` (jev picks each cast from plays code aimed), `STANCE` (jev picks a plan and code casts
/// under it, `StanceDecisionSource`) or `CARD` (jev picks the card from what each card does, code
/// aims it).
#[derive(Clone, PartialEq, Eq)]
pub struct LlmBotProperties {
    key_secret: String,
    pub timeout_ms: i32,
    pub min_interval_ms: i32,
    pub pool_size: i32,
    pub jev_url: String,
    pub jev_default_model: String,
    pub openrouter_url: String,
    pub openrouter_default_model: String,
    pub unavailable_minutes: i32,
    pub jev_min_interval_ms: i32,
    pub jev_mode: String,
}

/// The raw values before normalisation, `None` where the property is unset. The record
/// constructor of the Java class.
#[derive(Debug, Clone, Default)]
pub struct LlmBotPropertyValues {
    pub key_secret: Option<String>,
    pub timeout_ms: Option<i32>,
    pub min_interval_ms: Option<i32>,
    pub pool_size: Option<i32>,
    pub jev_url: Option<String>,
    pub jev_default_model: Option<String>,
    pub openrouter_url: Option<String>,
    pub openrouter_default_model: Option<String>,
    pub unavailable_minutes: Option<i32>,
    pub jev_min_interval_ms: Option<i32>,
    pub jev_mode: Option<String>,
}

impl LlmBotProperties {
    pub fn new(values: LlmBotPropertyValues) -> Self {
        let jev_mode = blank_to(values.jev_mode.as_deref(), JEV_MODE_STANCE).to_ascii_uppercase();
        Self {
            key_secret: values.key_secret.unwrap_or_default(),
            timeout_ms: values
                .timeout_ms
                .filter(|&value| value >= 1)
                .unwrap_or(DEFAULT_TIMEOUT_MS),
            min_interval_ms: values
                .min_interval_ms
                .filter(|&value| value >= 0)
                .unwrap_or(DEFAULT_MIN_INTERVAL_MS),
            pool_size: values
                .pool_size
                .filter(|&value| value >= 1)
                .unwrap_or(DEFAULT_POOL_SIZE),
            jev_url: blank_to(values.jev_url.as_deref(), DEFAULT_JEV_URL),
            jev_default_model: blank_to(values.jev_default_model.as_deref(), DEFAULT_JEV_MODEL),
            openrouter_url: blank_to(values.openrouter_url.as_deref(), DEFAULT_OPENROUTER_URL),
            openrouter_default_model: blank_to(
                values.openrouter_default_model.as_deref(),
                DEFAULT_OPENROUTER_MODEL,
            ),
            unavailable_minutes: values
                .unavailable_minutes
                .filter(|&value| value >= 1)
                .unwrap_or(DEFAULT_UNAVAILABLE_MINUTES),
            jev_min_interval_ms: values
                .jev_min_interval_ms
                .filter(|&value| value >= 0)
                .unwrap_or(DEFAULT_JEV_MIN_INTERVAL_MS),
            jev_mode: match jev_mode.as_str() {
                JEV_MODE_PLAY => JEV_MODE_PLAY,
                JEV_MODE_CARD => JEV_MODE_CARD,
                _ => JEV_MODE_STANCE,
            }
            .to_string(),
        }
    }

    /// Binds the `${ENV:default}` placeholders `application.yml` declares under `bot.llm`.
    pub fn from_source(source: &PropertySource) -> Result<LlmBotProperties, ConfigError> {
        Ok(Self::new(LlmBotPropertyValues {
            key_secret: source.string("LLM_KEY_SECRET"),
            timeout_ms: source.optional_parsed("BOT_LLM_TIMEOUT_MS")?,
            min_interval_ms: source.optional_parsed("BOT_LLM_MIN_INTERVAL_MS")?,
            pool_size: source.optional_parsed("BOT_LLM_POOL_SIZE")?,
            jev_url: source.string("BOT_LLM_JEV_URL"),
            jev_default_model: source.string("BOT_LLM_JEV_DEFAULT_MODEL"),
            openrouter_url: source.string("BOT_LLM_OPENROUTER_URL"),
            openrouter_default_model: source.string("BOT_LLM_OPENROUTER_DEFAULT_MODEL"),
            unavailable_minutes: source.optional_parsed("BOT_LLM_UNAVAILABLE_MINUTES")?,
            jev_min_interval_ms: source.optional_parsed("BOT_LLM_JEV_MIN_INTERVAL_MS")?,
            jev_mode: source.string("BOT_LLM_JEV_MODE"),
        }))
    }

    /// Every setting at its default and no secret: the LLM brains are off.
    pub fn defaults() -> Self {
        Self::new(LlmBotPropertyValues::default())
    }

    pub fn key_secret(&self) -> &str {
        &self.key_secret
    }

    pub fn has_key_secret(&self) -> bool {
        !self.key_secret.trim().is_empty()
    }

    pub fn jev_stance(&self) -> bool {
        self.jev_mode == JEV_MODE_STANCE
    }

    pub fn jev_card(&self) -> bool {
        self.jev_mode == JEV_MODE_CARD
    }
}

impl Default for LlmBotProperties {
    fn default() -> Self {
        Self::defaults()
    }
}

// The secret must never reach a log line through an accidental `{:?}`.
impl std::fmt::Debug for LlmBotProperties {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LlmBotProperties")
            .field(
                "key_secret",
                &if self.has_key_secret() {
                    "<set>"
                } else {
                    "<blank>"
                },
            )
            .field("timeout_ms", &self.timeout_ms)
            .field("min_interval_ms", &self.min_interval_ms)
            .field("pool_size", &self.pool_size)
            .field("jev_url", &self.jev_url)
            .field("jev_default_model", &self.jev_default_model)
            .field("openrouter_url", &self.openrouter_url)
            .field("openrouter_default_model", &self.openrouter_default_model)
            .field("unavailable_minutes", &self.unavailable_minutes)
            .field("jev_min_interval_ms", &self.jev_min_interval_ms)
            .field("jev_mode", &self.jev_mode)
            .finish()
    }
}

fn blank_to(value: Option<&str>, fallback: &str) -> String {
    match value.map(java_trim) {
        Some(trimmed) if !trimmed.is_empty() => trimmed.to_string(),
        _ => fallback.to_string(),
    }
}

/// `String.trim()`: strips every leading and trailing character at or below U+0020.
pub(crate) fn java_trim(value: &str) -> &str {
    value.trim_matches(|character: char| character <= ' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    // LlmBotPropertiesScanTest.bindsSetKeysAndDefaultsTheRest
    #[test]
    fn binds_set_keys_and_defaults_the_rest() {
        let properties = LlmBotProperties::from_source(&PropertySource::from_pairs(&[
            ("LLM_KEY_SECRET", "s3cret"),
            ("BOT_LLM_TIMEOUT_MS", "2500"),
            ("BOT_LLM_JEV_MIN_INTERVAL_MS", "250"),
        ]))
        .expect("valid properties");

        assert!(properties.has_key_secret());
        assert_eq!(properties.timeout_ms, 2500);
        assert_eq!(properties.min_interval_ms, DEFAULT_MIN_INTERVAL_MS);
        assert_eq!(properties.jev_min_interval_ms, 250);
        assert_eq!(properties.pool_size, DEFAULT_POOL_SIZE);
        assert_eq!(properties.jev_url, "https://api.typesafe.ai/v1/systemone");
        assert_eq!(properties.jev_default_model, "jev-latest");
        assert_eq!(
            properties.openrouter_url,
            "https://openrouter.ai/api/v1/chat/completions"
        );
        assert_eq!(properties.openrouter_default_model, "openrouter/auto");
        assert!(!format!("{properties:?}").contains("s3cret"));
    }

    // LlmBotPropertiesScanTest.jevGetsItsOwnShorterIntervalByDefault
    #[test]
    fn jev_gets_its_own_shorter_interval_by_default() {
        let defaults = LlmBotProperties::defaults();

        assert_eq!(defaults.jev_min_interval_ms, 500);
        assert_eq!(defaults.min_interval_ms, 1_500);
        assert!(!defaults.has_key_secret());
        assert!(defaults.jev_stance());
    }

    #[test]
    fn normalises_out_of_range_and_blank_values_as_the_record_constructor_does() {
        let properties = LlmBotProperties::from_source(&PropertySource::from_pairs(&[
            ("LLM_KEY_SECRET", "   "),
            ("BOT_LLM_TIMEOUT_MS", "0"),
            ("BOT_LLM_MIN_INTERVAL_MS", "-1"),
            ("BOT_LLM_POOL_SIZE", ""),
            ("BOT_LLM_JEV_URL", "  https://jev.test/v1  "),
            ("BOT_LLM_OPENROUTER_DEFAULT_MODEL", " "),
            ("BOT_LLM_UNAVAILABLE_MINUTES", "0"),
            ("BOT_LLM_JEV_MODE", "card"),
        ]))
        .expect("valid properties");

        assert!(!properties.has_key_secret());
        assert_eq!(properties.timeout_ms, DEFAULT_TIMEOUT_MS);
        assert_eq!(properties.min_interval_ms, DEFAULT_MIN_INTERVAL_MS);
        assert_eq!(properties.pool_size, DEFAULT_POOL_SIZE);
        assert_eq!(properties.jev_url, "https://jev.test/v1");
        assert_eq!(
            properties.openrouter_default_model,
            DEFAULT_OPENROUTER_MODEL
        );
        assert_eq!(properties.unavailable_minutes, DEFAULT_UNAVAILABLE_MINUTES);
        assert_eq!(properties.jev_mode, JEV_MODE_CARD);
        assert!(properties.jev_card());
    }

    #[test]
    fn an_unknown_jev_mode_plays_in_stance_mode() {
        let properties = LlmBotProperties::from_source(&PropertySource::from_pairs(&[(
            "BOT_LLM_JEV_MODE",
            "chaos",
        )]))
        .expect("valid properties");

        assert_eq!(properties.jev_mode, JEV_MODE_STANCE);
    }

    #[test]
    fn a_number_that_does_not_parse_is_a_configuration_error() {
        assert!(
            LlmBotProperties::from_source(&PropertySource::from_pairs(&[(
                "BOT_LLM_POOL_SIZE",
                "four"
            )]))
            .is_err()
        );
    }
}
