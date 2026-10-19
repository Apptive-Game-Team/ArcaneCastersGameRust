//! Size and queue depth of the pool the bot ticks run on (Java's
//! `BotExecutorConfig.BotExecutorProperties`). A `pool_size` of zero, the default, means one
//! thread per available processor.

use crate::config::property_source::{ConfigError, PropertySource};

const FALLBACK_QUEUE_CAPACITY: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotExecutorProperties {
    pub pool_size: usize,
    pub queue_capacity: usize,
}

impl BotExecutorProperties {
    pub fn from_source(source: &PropertySource) -> Result<BotExecutorProperties, ConfigError> {
        let pool_size: i64 = source.parsed(&["BOT_EXECUTOR_POOL_SIZE"], 0)?;
        let queue_capacity: i64 = source.parsed(
            &["BOT_EXECUTOR_QUEUE_CAPACITY"],
            FALLBACK_QUEUE_CAPACITY as i64,
        )?;
        Ok(BotExecutorProperties {
            pool_size: usize::try_from(pool_size)
                .ok()
                .filter(|&size| size >= 1)
                .unwrap_or_else(available_processors),
            queue_capacity: usize::try_from(queue_capacity)
                .ok()
                .filter(|&capacity| capacity >= 1)
                .unwrap_or(FALLBACK_QUEUE_CAPACITY),
        })
    }
}

fn available_processors() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
}
