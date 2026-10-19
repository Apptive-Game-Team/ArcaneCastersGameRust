//! Port of `J/game/config/GameTickProperties.java`.
//!
//! How many frames per second a game loop runs when the session does not ask for its own rate.
//! Property: `game.tick-rate`. The shared servers stay at 20; a locally hosted server can run
//! faster because every timer in the simulation counts seconds, not frames.

use thiserror::Error;

pub const DEFAULT_TICK_RATE: i32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("tickRate must be positive: {0}")]
pub struct InvalidTickRate(pub i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameTickProperties {
    pub tick_rate: i32,
}

impl GameTickProperties {
    /// `None` falls back to [`DEFAULT_TICK_RATE`], as the Java record constructor does.
    pub fn new(tick_rate: Option<i32>) -> Result<Self, InvalidTickRate> {
        let tick_rate = match tick_rate {
            None => DEFAULT_TICK_RATE,
            Some(value) => validate(value)?,
        };
        Ok(Self { tick_rate })
    }
}

impl Default for GameTickProperties {
    fn default() -> Self {
        Self {
            tick_rate: DEFAULT_TICK_RATE,
        }
    }
}

pub fn validate(tick_rate: i32) -> Result<i32, InvalidTickRate> {
    if tick_rate <= 0 {
        return Err(InvalidTickRate(tick_rate));
    }
    Ok(tick_rate)
}
