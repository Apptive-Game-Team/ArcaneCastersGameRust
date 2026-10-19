//! Settings for outbound calls from this game server to the lobby.
//!
//! The lobby keeps match ticket state in Redis, so a finished session has to be reported over
//! HTTP. Everything here is environment-driven: no URL and no credential belongs in source.
//! When `base_url` or `service_token_path` is missing the caller degrades to a log line rather
//! than fail, because a lost notification is recoverable through the lobby's reconciler while a
//! broken session teardown is not.

use std::time::Duration;

use crate::config::property_source::{ConfigError, DurationUnit, PropertySource};
use crate::config::strip_trailing_slashes;

const FALLBACK_REQUEST_TIMEOUT: Duration = Duration::from_millis(1000);
const FALLBACK_MAX_ATTEMPTS: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LobbyProperties {
    pub base_url: Option<String>,
    pub service_token_path: Option<String>,
    pub request_timeout: Duration,
    pub max_attempts: u32,
}

impl LobbyProperties {
    /// Applies the record's compact-constructor fallbacks.
    pub fn new(
        base_url: Option<String>,
        service_token_path: Option<String>,
        request_timeout: Option<Duration>,
        max_attempts: Option<i64>,
    ) -> LobbyProperties {
        LobbyProperties {
            base_url: base_url.map(|value| strip_trailing_slashes(&value)),
            service_token_path,
            request_timeout: request_timeout
                .filter(|timeout| !timeout.is_zero())
                .unwrap_or(FALLBACK_REQUEST_TIMEOUT),
            max_attempts: max_attempts
                .filter(|&attempts| attempts >= 1)
                .and_then(|attempts| u32::try_from(attempts).ok())
                .unwrap_or(FALLBACK_MAX_ATTEMPTS),
        }
    }

    pub fn from_source(source: &PropertySource) -> Result<LobbyProperties, ConfigError> {
        // `@DurationUnit(ChronoUnit.MILLIS)`: a bare number is milliseconds.
        let request_timeout = Some(source.duration(
            &["LOBBY_REQUEST_TIMEOUT_MS"],
            FALLBACK_REQUEST_TIMEOUT,
            DurationUnit::Millis,
        )?);
        let max_attempts = source.optional_parsed::<i64>("LOBBY_MAX_ATTEMPTS")?;
        Ok(LobbyProperties::new(
            Some(source.string("LOBBY_BASE_URL").unwrap_or_default()),
            Some(source.string("JWT_FILE_PATH").unwrap_or_default()),
            request_timeout,
            max_attempts,
        ))
    }

    /// Whether a lobby endpoint is configured at all; without one nothing can be sent.
    pub fn has_base_url(&self) -> bool {
        self.base_url
            .as_deref()
            .is_some_and(|url| !url.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_the_keys_declared_in_application_yml() {
        let properties = LobbyProperties::from_source(&PropertySource::from_pairs(&[
            ("LOBBY_BASE_URL", "http://lobby:8080"),
            ("JWT_FILE_PATH", "/run/secrets/lobby.token"),
            ("LOBBY_REQUEST_TIMEOUT_MS", "1000"),
            ("LOBBY_MAX_ATTEMPTS", "2"),
        ]))
        .unwrap();
        assert_eq!(properties.base_url.as_deref(), Some("http://lobby:8080"));
        assert_eq!(
            properties.service_token_path.as_deref(),
            Some("/run/secrets/lobby.token")
        );
        assert_eq!(properties.request_timeout, Duration::from_millis(1000));
        assert_eq!(properties.max_attempts, 2);
        assert!(properties.has_base_url());
    }

    #[test]
    fn unset_environment_leaves_the_notification_disabled_instead_of_broken() {
        let properties = LobbyProperties::from_source(&PropertySource::from_pairs(&[
            ("LOBBY_BASE_URL", ""),
            ("JWT_FILE_PATH", ""),
        ]))
        .unwrap();
        assert!(!properties.has_base_url());
        assert_eq!(properties.service_token_path.as_deref(), Some(""));
        assert!(!properties.request_timeout.is_zero());
        assert!(properties.max_attempts >= 1);
    }

    #[test]
    fn trailing_slashes_in_base_url_do_not_double_up_on_the_path() {
        let properties = LobbyProperties::from_source(&PropertySource::from_pairs(&[(
            "LOBBY_BASE_URL",
            "http://lobby:8080/",
        )]))
        .unwrap();
        assert_eq!(properties.base_url.as_deref(), Some("http://lobby:8080"));
    }
}
