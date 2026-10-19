//! Settings for the self-play bot games the server keeps running on its own.
//!
//! `target_games` is the number of sessions the scheduler tops the server back up to on every
//! check; the default of 1 reproduces the original "one bot game while idle" behaviour. Raise it
//! to generate a synthetic load for profiling. `max_sessions_per_sweep` spreads the ramp-up over
//! several sweeps (Java's `BotGameScheduler.SweepProperties`).

use std::time::Duration;

use crate::config::property_source::{ConfigError, PropertySource};

const FALLBACK_MAX_SESSIONS_PER_SWEEP: i32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotAutoMatchProperties {
    pub enabled: bool,
    pub target_games: i32,
    pub check_interval: Duration,
    pub max_sessions_per_sweep: i32,
}

impl BotAutoMatchProperties {
    pub fn from_source(source: &PropertySource) -> Result<BotAutoMatchProperties, ConfigError> {
        let max_sessions_per_sweep: i32 = source.parsed(
            &["BOT_AUTO_MATCH_MAX_SESSIONS_PER_SWEEP"],
            FALLBACK_MAX_SESSIONS_PER_SWEEP,
        )?;
        Ok(BotAutoMatchProperties {
            enabled: source.boolean(&["BOT_AUTO_MATCH_ENABLED"], true)?,
            target_games: source.parsed(&["BOT_AUTO_MATCH_TARGET_GAMES"], 1)?,
            check_interval: Duration::from_millis(
                source.parsed(&["BOT_AUTO_MATCH_CHECK_INTERVAL_MS"], 60_000)?,
            ),
            max_sessions_per_sweep: if max_sessions_per_sweep < 1 {
                FALLBACK_MAX_SESSIONS_PER_SWEEP
            } else {
                max_sessions_per_sweep
            },
        })
    }
}
