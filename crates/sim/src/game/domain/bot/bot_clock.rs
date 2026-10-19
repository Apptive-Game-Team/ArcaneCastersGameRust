//! `System.currentTimeMillis()` as an injectable seam. The bot reads the wall clock for its
//! silence deadline, its thinking delay and its emote timing; tests drive these with a fake.

use std::time::{SystemTime, UNIX_EPOCH};

/// Shared with the bot executor thread, so `Send + Sync`.
pub trait MillisClock: Send + Sync {
    fn now_millis(&self) -> i64;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemMillisClock;

impl MillisClock for SystemMillisClock {
    fn now_millis(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or(0)
    }
}
