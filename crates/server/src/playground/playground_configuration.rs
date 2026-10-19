//! Port of `J/playground/PlaygroundConfiguration.java`: the clock a playground's lifetime is
//! measured on, a bean of its own so tests can move time.

use std::time::SystemTime;

/// `java.time.Clock`, the one method the playground reads.
pub trait PlaygroundClock: Send + Sync {
    fn instant(&self) -> SystemTime;
}

/// `Clock.systemUTC()`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemPlaygroundClock;

impl PlaygroundClock for SystemPlaygroundClock {
    fn instant(&self) -> SystemTime {
        SystemTime::now()
    }
}
