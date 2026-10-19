//! How often [`LoopFpsMetrics`](crate::session::service::loop_fps_metrics::LoopFpsMetrics)
//! samples the running loops (`loop.fps.sample-interval-ms`).

use std::time::Duration;

use crate::config::property_source::{ConfigError, PropertySource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopFpsProperties {
    /// The sample's fixed delay.
    pub sample_interval: Duration,
}

impl LoopFpsProperties {
    pub fn from_source(source: &PropertySource) -> Result<LoopFpsProperties, ConfigError> {
        Ok(LoopFpsProperties {
            sample_interval: Duration::from_millis(
                source.parsed(&["LOOP_FPS_SAMPLE_INTERVAL_MS"], 2000)?,
            ),
        })
    }
}
