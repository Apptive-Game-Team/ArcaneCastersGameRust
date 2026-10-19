//! Operational alerts posted to Discord.
//!
//! The webhook is the same one the log appender is configured with, so a deployment that
//! already sets `DISCORD_WEBHOOK_URL` needs no new configuration. An empty URL disables
//! alerting outright, which is what local runs and tests get.
//!
//! `fps_threshold_ratio` is a share of each session's own tick rate, not a frame rate: sessions
//! run at different rates, so 15 fps is a struggling 20-FPS loop and a dead 60-FPS one.
//!
//! `cooldown` is what keeps a degraded server from emptying itself into the channel: a box
//! holding fifty sessions below the threshold has one problem, not fifty, and it still has that
//! problem on the next sweep two seconds later.

use std::time::Duration;

use crate::config::property_source::{ConfigError, DurationUnit, PropertySource};

const FALLBACK_FPS_THRESHOLD_RATIO: f64 = 0.75;
const FALLBACK_COOLDOWN: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, PartialEq)]
pub struct AlertProperties {
    pub enabled: bool,
    pub discord_webhook_url: String,
    pub fps_threshold_ratio: f64,
    pub cooldown: Duration,
}

impl AlertProperties {
    pub fn new(
        enabled: Option<bool>,
        discord_webhook_url: Option<&str>,
        fps_threshold_ratio: Option<f64>,
        cooldown: Option<Duration>,
    ) -> AlertProperties {
        AlertProperties {
            enabled: enabled.unwrap_or(true),
            discord_webhook_url: discord_webhook_url.unwrap_or("").trim().to_string(),
            fps_threshold_ratio: fps_threshold_ratio.unwrap_or(FALLBACK_FPS_THRESHOLD_RATIO),
            cooldown: cooldown.unwrap_or(FALLBACK_COOLDOWN),
        }
    }

    pub fn from_source(source: &PropertySource) -> Result<AlertProperties, ConfigError> {
        Ok(AlertProperties::new(
            Some(source.boolean(&["ALERT_ENABLED"], true)?),
            source.get("DISCORD_WEBHOOK_URL"),
            Some(source.parsed(&["ALERT_FPS_THRESHOLD_RATIO"], FALLBACK_FPS_THRESHOLD_RATIO)?),
            Some(source.duration(&["ALERT_COOLDOWN"], FALLBACK_COOLDOWN, DurationUnit::Millis)?),
        ))
    }

    pub fn active(&self) -> bool {
        self.enabled && !self.discord_webhook_url.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_webhook_url_deactivates_the_properties() {
        assert!(!AlertProperties::new(Some(true), Some("  "), None, None).active());
        assert!(
            !AlertProperties::new(
                Some(false),
                Some("https://discord.example/webhook"),
                None,
                None
            )
            .active()
        );
        assert!(
            AlertProperties::new(None, Some("https://discord.example/webhook"), None, None)
                .active()
        );
    }

    #[test]
    fn defaults_match_application_yml() {
        let properties = AlertProperties::from_source(&PropertySource::default()).unwrap();
        assert!(properties.enabled);
        assert_eq!(properties.fps_threshold_ratio, 0.75);
        assert_eq!(properties.cooldown, Duration::from_secs(300));
        assert!(!properties.active());
    }
}
