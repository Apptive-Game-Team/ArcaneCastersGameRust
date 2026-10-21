//! Port of `J/local/LocalProfileConfiguration.java` and `application-local.yml`.
//!
//! Replaces the external dependencies of a shared server for a server the desktop client runs:
//! PostgreSQL becomes the in-memory [`LocalDatabase`](super::local_database::LocalDatabase)
//! loaded from the client's static data, the account server's JSON Web Key Set becomes the
//! client's init token, and nothing is reported to the lobby.

use crate::config::AppConfig;
use crate::config::property_source::{ConfigError, PropertySource};

/// Every setting of a locally hosted server. The process environment and `./.env` are not read:
/// a player's machine has nothing to configure, and nothing there may change what the client
/// launched.
pub const LOCAL_PROPERTIES: &[(&str, &str)] = &[
    // Port 0 lets the operating system pick a free port, which the ready line reports. The
    // launcher binds 127.0.0.1 only, so no firewall prompt appears.
    ("PORT", "0"),
    ("EXTERNAL_PORT", "0"),
    ("PROTOCOL", "http"),
    ("DOMAIN", "127.0.0.1"),
    ("MAX_SESSIONS", "1"),
    ("BOT_AUTO_MATCH_ENABLED", "false"),
    ("ALERT_ENABLED", "false"),
    ("PLAYGROUND_ENABLED", "false"),
    // Never read a provider key on the player's machine: every LLM persona plays with the rule
    // brain locally.
    ("LLM_KEY_SECRET", ""),
];

pub fn local_configuration() -> Result<AppConfig, ConfigError> {
    AppConfig::from_source(&PropertySource::from_pairs(LOCAL_PROPERTIES))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_off_everything_that_reaches_outside_the_machine() {
        let config = local_configuration().unwrap();
        assert_eq!(config.server.port, 0);
        assert_eq!(config.server.max_sessions, 1);
        assert!(!config.bot_auto_match.enabled);
        assert!(!config.alert.enabled);
        assert!(!config.playground.enabled);
        assert!(config.datasource.url.is_none());
        assert!(config.account.url.is_none());
        assert!(config.discord_webhook_url.is_none());
        assert!(!config.bot_llm.has_key_secret());
    }
}
