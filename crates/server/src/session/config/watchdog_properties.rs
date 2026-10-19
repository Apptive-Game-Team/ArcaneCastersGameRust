//! Loop watchdog tuning. The threshold is how long a session's last completed frame may age
//! before the session counts as stuck; a healthy loop refreshes it every frame (50ms at 20 FPS),
//! so the 10s default is two hundred missed frames at that rate - far beyond any pause.

use std::time::Duration;

use crate::config::property_source::{ConfigError, DurationUnit, PropertySource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchdogProperties {
    /// `watchdog.check-interval-ms`, the sweep's fixed delay.
    pub check_interval: Duration,
    pub stuck_threshold: Duration,
}

impl WatchdogProperties {
    pub fn from_source(source: &PropertySource) -> Result<WatchdogProperties, ConfigError> {
        Ok(WatchdogProperties {
            check_interval: Duration::from_millis(
                source.parsed(&["WATCHDOG_CHECK_INTERVAL_MS"], 5000)?,
            ),
            stuck_threshold: source.duration(
                &["WATCHDOG_STUCK_THRESHOLD"],
                Duration::from_secs(10),
                DurationUnit::Millis,
            )?,
        })
    }
}
