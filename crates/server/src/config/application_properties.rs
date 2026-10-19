//! Every value `application.yml` declares, read once at startup into one typed struct.

use crate::alert::config::alert_properties::AlertProperties;
use crate::auth::config::account_properties::AccountProperties;
use crate::bot::config::bot_auto_match_properties::BotAutoMatchProperties;
use crate::bot::llm::llm_bot_properties::LlmBotProperties;
use crate::config::property_source::{ConfigError, PropertySource};
use crate::game::config::bot_executor_properties::BotExecutorProperties;
use crate::game::config::game_map_properties::GameMapProperties;
use crate::game::config::game_tick_properties::GameTickProperties;
use crate::lobby::config::lobby_properties::LobbyProperties;
use crate::playground::playground_properties::PlaygroundProperties;
use crate::preview::preview_properties::PreviewProperties;
use crate::server::config::server_identity_properties::ServerIdentityProperties;
use crate::session::config::loop_fps_properties::LoopFpsProperties;
use crate::session::config::watchdog_properties::WatchdogProperties;

/// `spring.application.name`, also the `application` tag on every metric.
pub const APPLICATION_NAME: &str = "word-online-server";

/// `spring.datasource.*`. `url` arrives in JDBC form (`jdbc:postgresql://host:port/db`).
#[derive(Clone, PartialEq, Eq)]
pub struct DatasourceProperties {
    pub url: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl std::fmt::Debug for DatasourceProperties {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatasourceProperties")
            .field("url", &self.url)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}

impl DatasourceProperties {
    /// `url` without the `jdbc:` prefix, so `postgresql://host:port/db?...` is left, which
    /// `sqlx` accepts. User and password stay separate, as JDBC keeps them.
    pub fn connection_url(&self) -> Option<String> {
        self.url.as_deref().map(|url| {
            url.trim()
                .strip_prefix("jdbc:")
                .unwrap_or(url.trim())
                .to_string()
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub server: ServerIdentityProperties,
    /// `management.server.port`.
    pub management_port: u16,
    pub datasource: DatasourceProperties,
    /// `logging.discord-webhook-url`.
    pub discord_webhook_url: Option<String>,
    pub bot_auto_match: BotAutoMatchProperties,
    pub bot_executor: BotExecutorProperties,
    /// `bot.llm.*`.
    pub bot_llm: LlmBotProperties,
    pub account: AccountProperties,
    pub lobby: LobbyProperties,
    pub alert: AlertProperties,
    pub watchdog: WatchdogProperties,
    /// `loop.fps.*`.
    pub loop_fps: LoopFpsProperties,
    pub playground: PlaygroundProperties,
    pub game_tick: GameTickProperties,
    pub game_map: GameMapProperties,
    pub preview: PreviewProperties,
}

impl AppConfig {
    /// Reads the process environment and `./.env`.
    pub fn load() -> Result<AppConfig, ConfigError> {
        AppConfig::from_source(&PropertySource::from_process())
    }

    pub fn from_source(source: &PropertySource) -> Result<AppConfig, ConfigError> {
        Ok(AppConfig {
            server: ServerIdentityProperties::from_source(source)?,
            management_port: source.parsed(&["MANAGEMENT_PORT"], 8081)?,
            datasource: DatasourceProperties {
                url: source.string("DATABASE_URL"),
                username: source.string("DATABASE_USER"),
                password: source.string("DATABASE_PW"),
            },
            discord_webhook_url: source.string("DISCORD_WEBHOOK_URL"),
            bot_auto_match: BotAutoMatchProperties::from_source(source)?,
            bot_executor: BotExecutorProperties::from_source(source)?,
            bot_llm: LlmBotProperties::from_source(source)?,
            account: AccountProperties::from_source(source),
            lobby: LobbyProperties::from_source(source)?,
            alert: AlertProperties::from_source(source)?,
            watchdog: WatchdogProperties::from_source(source)?,
            loop_fps: LoopFpsProperties::from_source(source)?,
            playground: PlaygroundProperties::from_source(source)?,
            game_tick: GameTickProperties::from_source(source)?,
            game_map: GameMapProperties::from_source(source)?,
            preview: PreviewProperties::from_source(source)?,
        })
    }

    /// Keys Java needs to boot (unresolvable placeholders) that are missing here. The Rust
    /// server still starts and logs them, so a container without them fails at the first use
    /// rather than at boot.
    pub fn missing_required_keys(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        let checks: [(&'static str, bool); 7] = [
            ("DATABASE_URL", self.datasource.url.is_some()),
            ("DATABASE_USER", self.datasource.username.is_some()),
            ("DATABASE_PW", self.datasource.password.is_some()),
            ("PROTOCOL", self.server.protocol.is_some()),
            ("DOMAIN", self.server.domain.is_some()),
            ("EXTERNAL_PORT", self.server.external_port.is_some()),
            ("ACCOUNT_SERVER_URL", self.account.url.is_some()),
        ];
        for (key, present) in checks {
            if !present {
                missing.push(key);
            }
        }
        missing
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::game::config::game_map_properties::Selection;

    #[test]
    fn defaults_match_application_yml() {
        let config = AppConfig::from_source(&PropertySource::default()).unwrap();
        assert_eq!(config.server.port, 7777);
        assert_eq!(config.management_port, 8081);
        assert_eq!(config.server.heartbeat_interval_ms, 10_000);
        assert_eq!(config.server.max_sessions, 100);
        assert!(config.bot_auto_match.enabled);
        assert_eq!(config.bot_auto_match.target_games, 1);
        assert_eq!(
            config.bot_auto_match.check_interval,
            Duration::from_secs(60)
        );
        assert_eq!(config.bot_auto_match.max_sessions_per_sweep, 5);
        assert!(config.bot_executor.pool_size >= 1);
        assert_eq!(config.bot_executor.queue_capacity, 64);
        assert_eq!(config.lobby.request_timeout, Duration::from_millis(1000));
        assert_eq!(config.lobby.max_attempts, 2);
        assert_eq!(config.watchdog.check_interval, Duration::from_secs(5));
        assert_eq!(config.watchdog.stuck_threshold, Duration::from_secs(10));
        assert_eq!(config.loop_fps.sample_interval, Duration::from_secs(2));
        assert!(config.playground.enabled);
        assert_eq!(config.game_tick.tick_rate, 20);
        assert_eq!(config.game_map.selection, Selection::Random);
        assert_eq!(config.preview.max_objects, 512);
        assert_eq!(config.missing_required_keys().len(), 7);
    }

    #[test]
    fn reads_every_environment_variable() {
        let config = AppConfig::from_source(&PropertySource::from_pairs(&[
            ("PORT", "8080"),
            ("MANAGEMENT_PORT", "9090"),
            ("DATABASE_URL", "jdbc:postgresql://db:5432/game"),
            ("DATABASE_USER", "game"),
            ("DATABASE_PW", "secret"),
            ("PROTOCOL", "https"),
            ("DOMAIN", "game.example"),
            ("EXTERNAL_PORT", "443"),
            ("ACCOUNT_SERVER_URL", "http://account:8080"),
            ("WATCHDOG_STUCK_THRESHOLD", "30s"),
            ("LOOP_FPS_SAMPLE_INTERVAL_MS", "500"),
            ("ALERT_COOLDOWN", "1m"),
            ("BOT_AUTO_MATCH_ENABLED", "false"),
            ("GAME_TICK_RATE", "60"),
            ("GAME_MAP_SELECTION", "RIVER"),
            ("PLAYGROUND_ENABLED", "false"),
        ]))
        .unwrap();
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.management_port, 9090);
        assert_eq!(
            config.datasource.connection_url().as_deref(),
            Some("postgresql://db:5432/game")
        );
        assert_eq!(config.watchdog.stuck_threshold, Duration::from_secs(30));
        assert_eq!(config.loop_fps.sample_interval, Duration::from_millis(500));
        assert_eq!(config.alert.cooldown, Duration::from_secs(60));
        assert!(!config.bot_auto_match.enabled);
        assert_eq!(config.game_tick.tick_rate, 60);
        assert_eq!(config.game_map.selection, Selection::River);
        assert!(!config.playground.enabled);
        assert!(config.missing_required_keys().is_empty());
        assert!(!format!("{:?}", config.datasource).contains("secret"));
    }

    #[test]
    fn a_non_positive_tick_rate_fails_like_java() {
        let error = AppConfig::from_source(&PropertySource::from_pairs(&[("GAME_TICK_RATE", "0")]))
            .unwrap_err();
        assert!(error.reason.contains("tickRate must be positive"));
    }
}
