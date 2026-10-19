//! `ParameterService` as the simulation's [`ParameterSource`].

use std::sync::Arc;

use ac_data::game::parameter_service::ParameterService;
use ac_sim::game::domain::parameters::ParameterSource;
use tracing::error;

use super::cache_invalidation::CacheInvalidation;

/// Lower-cases the object name and caches hits and misses (inside `ac-data`). A failed query
/// reads as a missing row: the caller's `get_value` then fails the way Java's exception does,
/// at the same isolation boundary.
pub struct DatabaseParameterSource {
    service: Arc<ParameterService>,
}

impl DatabaseParameterSource {
    pub fn new(service: Arc<ParameterService>) -> Self {
        Self { service }
    }
}

impl ParameterSource for DatabaseParameterSource {
    fn find_value(&self, game_object: &str, parameter: &str) -> Option<f64> {
        match self.service.find_value_blocking(game_object, parameter) {
            Ok(value) => value,
            Err(failure) => {
                error!("[Parameter] lookup failed; {game_object}, {parameter}: {failure}");
                None
            }
        }
    }
}

impl CacheInvalidation for DatabaseParameterSource {
    fn invalidate_cache(&self) {
        self.service.invalidate_cache();
    }
}
