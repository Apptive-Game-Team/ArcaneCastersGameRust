use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

use sqlx::PgPool;
use tokio::runtime::Handle;
use tracing::{info, warn};

use crate::error::{DataError, DataResult};
use crate::game::parameter_repository;

/// Every parameter row, read in one query when the server starts and keyed
/// `"<lower-cased object>.<parameter>"` as [`parameter_repository::snapshot`] returns it. While it
/// is loaded a lookup never touches the database: a key that is absent has no row. A reload swaps
/// in a freshly read map rather than clearing this one, so a loop thread reading mid-reload sees
/// the old values or the new ones, never an empty map. It is `None` only when the startup load
/// failed; lookups then fall back to the per-row cache below.
type LoadedParameters = Option<Arc<BTreeMap<String, f64>>>;

/// Fallback for when the parameters could not be loaded in one query. Hits and misses are both
/// cached, the miss as `None`. A parameter the database has no row for
/// is a normal outcome for callers such as the bot spell stats and the prefab initializers, and
/// caching only hits left every one of those lookups doing a blocking round trip on the game loop
/// thread inside a 50 ms frame budget.
///
/// The object key is lower-cased before it reaches either the cache or the query, because
/// callers disagree about the case they pass.
#[derive(Debug, Default)]
pub struct ParameterCache {
    entries: RwLock<HashMap<String, HashMap<String, Option<f64>>>>,
    loaded: RwLock<LoadedParameters>,
}

impl ParameterCache {
    /// Drops the per-row entries. The loaded map stays until [`Self::apply_snapshot`] replaces it.
    pub fn invalidate(&self) {
        self.write().clear();
    }

    /// Installs a freshly read snapshot. At startup a failure leaves per-row lookups, which are
    /// slower but still play; refusing to start is not. On a reload a failure keeps the values
    /// already loaded.
    pub fn apply_snapshot(&self, snapshot: DataResult<BTreeMap<String, f64>>) {
        match snapshot {
            Ok(values) => {
                info!("[Parameter:Loaded] {} values", values.len());
                *self
                    .loaded
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(values));
            }
            Err(failure) => {
                let kept = self.loaded_map().is_some();
                warn!(
                    "[Parameter:Loading] could not read all parameters; {}: {failure}",
                    if kept {
                        "keeping the values loaded before"
                    } else {
                        "falling back to per-row lookups"
                    }
                );
            }
        }
    }

    fn loaded_map(&self) -> LoadedParameters {
        self.loaded
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// `Some(None)` is a cached miss; `None` is not cached yet.
    pub fn get(&self, game_object: &str, parameter: &str) -> Option<Option<f64>> {
        let key = game_object.to_lowercase();
        if let Some(loaded) = self.loaded_map() {
            return Some(loaded.get(&format!("{key}.{parameter}")).copied());
        }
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

    /// Reads every parameter row in one query. Called when the server starts and again by
    /// [`Self::invalidate_cache`].
    pub async fn load_all(&self) {
        let snapshot = parameter_repository::snapshot(&self.pool).await;
        self.cache.apply_snapshot(snapshot);
    }

    /// Reloads now instead of leaving the cache empty: an empty cache is refilled by whichever
    /// thread asks next, which is usually a loop thread. For the admin endpoint; must not be
    /// called from inside the async runtime.
    pub fn invalidate_cache(&self) {
        self.cache.invalidate();
        self.handle.block_on(self.load_all());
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

    fn failure() -> DataResult<BTreeMap<String, f64>> {
        Err(DataError::InvalidArgument("database down".into()))
    }

    #[test]
    fn loaded_parameters_answer_without_per_row_entries() {
        let cache = ParameterCache::default();
        cache.apply_snapshot(Ok(BTreeMap::from([("zap_mouse.mass".to_string(), 3.0)])));
        assert_eq!(cache.get("ZAP_MOUSE", "mass"), Some(Some(3.0)));
        // A key the snapshot lacks is a miss that never reaches the database.
        assert_eq!(cache.get("zap_mouse", "radius"), Some(None));
    }

    #[test]
    fn a_failed_load_falls_back_to_per_row_lookups() {
        let cache = ParameterCache::default();
        cache.apply_snapshot(failure());
        assert_eq!(cache.get("zap_mouse", "mass"), None);
    }

    #[test]
    fn a_reload_replaces_the_values_and_a_failed_reload_keeps_them() {
        let cache = ParameterCache::default();
        cache.apply_snapshot(Ok(BTreeMap::from([("zap_mouse.mass".to_string(), 3.0)])));
        cache.invalidate();
        cache.apply_snapshot(Ok(BTreeMap::from([("zap_mouse.mass".to_string(), 5.0)])));
        assert_eq!(cache.get("zap_mouse", "mass"), Some(Some(5.0)));

        cache.invalidate();
        cache.apply_snapshot(failure());
        assert_eq!(cache.get("zap_mouse", "mass"), Some(Some(5.0)));
    }

    #[test]
    fn invalidate_clears_everything() {
        let cache = ParameterCache::default();
        cache.put("a", "b", Some(1.0));
        cache.invalidate();
        assert_eq!(cache.get("a", "b"), None);
    }
}
