use std::collections::HashMap;
use std::sync::RwLock;

use sqlx::PgPool;
use tokio::runtime::Handle;

use crate::error::{DataError, DataResult};
use crate::game::parameter_repository;

/// Hits and misses are both cached, the miss as `None`. A parameter the database has no row for
/// is a normal outcome for callers such as the bot spell stats and the prefab initializers, and
/// caching only hits left every one of those lookups doing a blocking round trip on the game loop
/// thread inside a 50 ms frame budget.
///
/// The object key is lower-cased before it reaches either the cache or the query, because
/// callers disagree about the case they pass.
#[derive(Debug, Default)]
pub struct ParameterCache {
    entries: RwLock<HashMap<String, HashMap<String, Option<f64>>>>,
}

impl ParameterCache {
    pub fn invalidate(&self) {
        self.write().clear();
    }

    /// `Some(None)` is a cached miss; `None` is not cached yet.
    pub fn get(&self, game_object: &str, parameter: &str) -> Option<Option<f64>> {
        let key = game_object.to_lowercase();
        self.read()
            .get(&key)
            .and_then(|parameters| parameters.get(parameter))
            .copied()
    }

    pub fn put(&self, game_object: &str, parameter: &str, value: Option<f64>) {
        self.write()
            .entry(game_object.to_lowercase())
            .or_default()
            .insert(parameter.to_string(), value);
    }

    fn read(
        &self,
    ) -> std::sync::RwLockReadGuard<'_, HashMap<String, HashMap<String, Option<f64>>>> {
        self.entries
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn write(
        &self,
    ) -> std::sync::RwLockWriteGuard<'_, HashMap<String, HashMap<String, Option<f64>>>> {
        self.entries
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub struct ParameterService {
    pool: PgPool,
    handle: Handle,
    cache: ParameterCache,
}

impl ParameterService {
    /// `handle` is the runtime that drives the queries for the `*_blocking` methods.
    pub fn new(pool: PgPool, handle: Handle) -> Self {
        Self {
            pool,
            handle,
            cache: ParameterCache::default(),
        }
    }

    pub fn invalidate_cache(&self) {
        self.cache.invalidate();
    }

    pub async fn find_value(
        &self,
        game_object: &str,
        parameter_name: &str,
    ) -> DataResult<Option<f64>> {
        if let Some(cached) = self.cache.get(game_object, parameter_name) {
            return Ok(cached);
        }
        let value =
            parameter_repository::get_parameter_value(&self.pool, game_object, parameter_name)
                .await?;
        self.cache.put(game_object, parameter_name, value);
        Ok(value)
    }

    pub async fn get_value(&self, game_object: &str, parameter_name: &str) -> DataResult<f64> {
        self.find_value(game_object, parameter_name)
            .await?
            .ok_or_else(|| {
                DataError::InvalidArgument(format!(
                    "Parameter not found: {game_object}, {parameter_name}"
                ))
            })
    }

    pub async fn get_value_or_default(
        &self,
        game_object: &str,
        parameter_name: &str,
        default_value: f64,
    ) -> DataResult<f64> {
        Ok(self
            .find_value(game_object, parameter_name)
            .await?
            .unwrap_or(default_value))
    }

    /// For session threads; must not be called from inside the async runtime.
    pub fn get_value_blocking(&self, game_object: &str, parameter_name: &str) -> DataResult<f64> {
        self.handle
            .block_on(self.get_value(game_object, parameter_name))
    }

    pub fn get_value_or_default_blocking(
        &self,
        game_object: &str,
        parameter_name: &str,
        default_value: f64,
    ) -> DataResult<f64> {
        self.handle
            .block_on(self.get_value_or_default(game_object, parameter_name, default_value))
    }

    pub fn find_value_blocking(
        &self,
        game_object: &str,
        parameter_name: &str,
    ) -> DataResult<Option<f64>> {
        self.handle
            .block_on(self.find_value(game_object, parameter_name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_hits_and_misses_under_lowercase_key() {
        let cache = ParameterCache::default();
        assert_eq!(cache.get("Fireball", "hp"), None);
        cache.put("Fireball", "hp", Some(3.0));
        cache.put("FIREBALL", "mana", None);
        assert_eq!(cache.get("fireball", "hp"), Some(Some(3.0)));
        assert_eq!(cache.get("FireBall", "mana"), Some(None));
        // Parameter names are case sensitive, as in Java.
        assert_eq!(cache.get("fireball", "HP"), None);
    }

    #[test]
    fn invalidate_clears_everything() {
        let cache = ParameterCache::default();
        cache.put("a", "b", Some(1.0));
        cache.invalidate();
        assert_eq!(cache.get("a", "b"), None);
    }
}
