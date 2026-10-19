//! How many frames per second a game loop runs when the session does not ask for its own rate.
//! Property `game.tick-rate`. The shared servers stay at 20; a locally hosted server can run
//! faster because every timer in the simulation counts seconds, not frames.

use crate::config::property_source::{ConfigError, PropertySource};

pub const DEFAULT_TICK_RATE: u32 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameTickProperties {
    pub tick_rate: u32,
}

impl GameTickProperties {
    pub fn from_source(source: &PropertySource) -> Result<GameTickProperties, ConfigError> {
        let names = ["GAME_TICKRATE", "GAME_TICK_RATE"];
        let tick_rate: i64 = source.parsed(&names, i64::from(DEFAULT_TICK_RATE))?;
        match u32::try_from(tick_rate) {
            Ok(rate) if rate > 0 => Ok(GameTickProperties { tick_rate: rate }),
            _ => Err(ConfigError {
                key: "game.tick-rate".to_string(),
                value: tick_rate.to_string(),
                reason: format!("tickRate must be positive: {tick_rate}"),
            }),
        }
    }
}
