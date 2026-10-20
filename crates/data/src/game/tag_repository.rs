//! Tag lookups are memoised because they sit inside the bot's scoring loop: the bot scores every
//! affordable recipe against every visible enemy 2.5 times a second per bot, and each pair used
//! to cost two SQL round trips. Tag data is reference data edited by admins, so the cache is
//! cleared through [`TagRepository::invalidate_cache`] rather than given a time to live.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use sqlx::PgPool;
use tokio::runtime::Handle;
use tracing::error;

use crate::error::DataResult;

pub type TagSet = Arc<BTreeSet<String>>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CounterWeightKey {
    attacker_tags: BTreeSet<String>,
    target_tags: BTreeSet<String>,
}

#[derive(Default)]
struct Caches {
    magic_tags: HashMap<i64, TagSet>,
    prefab_tags: HashMap<String, TagSet>,
    game_object_tags: HashMap<String, TagSet>,
    counter_weight: HashMap<CounterWeightKey, f64>,
}

pub struct TagRepository {
    pool: PgPool,
    handle: Handle,
    caches: Mutex<Caches>,
}

impl TagRepository {
    pub fn new(pool: PgPool, handle: Handle) -> Self {
        Self {
            pool,
            handle,
            caches: Mutex::new(Caches::default()),
        }
    }

    fn caches(&self) -> MutexGuard<'_, Caches> {
        self.caches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Reads every key the bots have already asked for again, then swaps the new maps in. Clearing
    /// instead left the next bot think to refill them one round trip at a time. The new maps are
    /// filled before any is swapped, so a failed reload keeps all the old values. For the admin
    /// endpoint; must not be called from inside the async runtime.
    pub fn invalidate_cache(&self) {
        if let Err(failure) = self.handle.block_on(self.reload()) {
            error!("[Tag] reload failed, keeping the cached values: {failure}");
        }
    }

    async fn reload(&self) -> DataResult<()> {
        let (magic_ids, game_object_names, prefab_names, counter_keys) = {
            let caches = self.caches();
            (
                caches.magic_tags.keys().copied().collect::<Vec<_>>(),
                caches.game_object_tags.keys().cloned().collect::<Vec<_>>(),
                caches.prefab_tags.keys().cloned().collect::<Vec<_>>(),
                caches.counter_weight.keys().cloned().collect::<Vec<_>>(),
            )
        };

        let mut magic_tags = HashMap::new();
        for magic_id in magic_ids {
            magic_tags.insert(magic_id, self.load_magic_tags(magic_id).await?);
        }

        let mut game_object_tags = HashMap::new();
        for name in game_object_names {
            let tags = self.load_game_object_tags(&name).await?;
            game_object_tags.insert(name, tags);
        }
        let mut prefab_tags = HashMap::new();
        for prefab_type_name in prefab_names {
            let name = to_game_object_name(&prefab_type_name);
            let tags = match game_object_tags.get(&name) {
                Some(tags) => tags.clone(),
                None => {
                    let tags = self.load_game_object_tags(&name).await?;
                    game_object_tags.insert(name, tags.clone());
                    tags
                }
            };
            prefab_tags.insert(prefab_type_name, tags);
        }

        let mut counter_weight = HashMap::new();
        for key in counter_keys {
            let weight = self.load_counter_weight(&key).await?;
            counter_weight.insert(key, weight);
        }

        *self.caches() = Caches {
            magic_tags,
            prefab_tags,
            game_object_tags,
            counter_weight,
        };
        Ok(())
    }

    async fn load_magic_tags(&self, magic_id: i64) -> DataResult<TagSet> {
        let names: Vec<String> = sqlx::query_scalar(
            "SELECT t.name FROM magic_tags mt JOIN tags t ON t.id = mt.tag_id \
             WHERE mt.magic_id = $1",
        )
        .bind(magic_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(Arc::new(names.into_iter().collect::<BTreeSet<_>>()))
    }

    async fn load_game_object_tags(&self, game_object_name: &str) -> DataResult<TagSet> {
        let names: Vec<String> = sqlx::query_scalar(
            "SELECT t.name FROM game_object_tags got \
             JOIN game_objects go ON go.id = got.game_object_id \
             JOIN tags t ON t.id = got.tag_id \
             WHERE go.name = $1",
        )
        .bind(game_object_name)
        .fetch_all(&self.pool)
        .await?;
        Ok(Arc::new(names.into_iter().collect::<BTreeSet<_>>()))
    }

    async fn load_counter_weight(&self, key: &CounterWeightKey) -> DataResult<f64> {
        let weight: Option<f64> = sqlx::query_scalar(
            "SELECT COALESCE(SUM(tcr.weight), 0)::float8 \
             FROM tag_counter_rules tcr \
             JOIN tags attacker ON attacker.id = tcr.attacker_tag_id \
             JOIN tags target ON target.id = tcr.target_tag_id \
             WHERE attacker.name = ANY($1) AND target.name = ANY($2)",
        )
        .bind(key.attacker_tags.iter().cloned().collect::<Vec<_>>())
        .bind(key.target_tags.iter().cloned().collect::<Vec<_>>())
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        Ok(weight.unwrap_or(0.0))
    }

    pub async fn get_magic_tags(&self, magic_id: i64) -> DataResult<TagSet> {
        if let Some(cached) = self.caches().magic_tags.get(&magic_id) {
            return Ok(cached.clone());
        }
        let tags = self.load_magic_tags(magic_id).await?;
        self.caches().magic_tags.insert(magic_id, tags.clone());
        Ok(tags)
    }

    pub async fn get_game_object_tags(&self, game_object_name: &str) -> DataResult<TagSet> {
        if let Some(cached) = self.caches().game_object_tags.get(game_object_name) {
            return Ok(cached.clone());
        }
        let tags = self.load_game_object_tags(game_object_name).await?;
        self.caches()
            .game_object_tags
            .insert(game_object_name.to_string(), tags.clone());
        Ok(tags)
    }

    /// Keyed by the prefab type name as well as by the game object name, so the repeated lookup
    /// also skips rebuilding the snake_case name. `prefab_type_name` is the Java `PrefabType`
    /// constant name (`PascalCase`).
    pub async fn get_game_object_tags_for_prefab(
        &self,
        prefab_type_name: &str,
    ) -> DataResult<TagSet> {
        if let Some(cached) = self.caches().prefab_tags.get(prefab_type_name) {
            return Ok(cached.clone());
        }
        let tags = self
            .get_game_object_tags(&to_game_object_name(prefab_type_name))
            .await?;
        self.caches()
            .prefab_tags
            .insert(prefab_type_name.to_string(), tags.clone());
        Ok(tags)
    }

    /// The weight is a pure function of the two tag sets: the SQL sums the rules matching any
    /// attacker tag against any target tag, so order and duplicates in the arguments do not
    /// change the result and set equality is the right cache key.
    pub async fn get_counter_weight(
        &self,
        attacker_tags: &[String],
        target_tags: &[String],
    ) -> DataResult<f64> {
        if attacker_tags.is_empty() || target_tags.is_empty() {
            return Ok(0.0);
        }
        let key = CounterWeightKey {
            attacker_tags: attacker_tags.iter().cloned().collect(),
            target_tags: target_tags.iter().cloned().collect(),
        };
        if let Some(cached) = self.caches().counter_weight.get(&key) {
            return Ok(*cached);
        }
        let weight = self.load_counter_weight(&key).await?;
        self.caches().counter_weight.insert(key, weight);
        Ok(weight)
    }

    // ---- blocking variants for session threads (never call from inside the runtime) ----

    pub fn get_magic_tags_blocking(&self, magic_id: i64) -> DataResult<TagSet> {
        self.handle.block_on(self.get_magic_tags(magic_id))
    }

    pub fn get_game_object_tags_blocking(&self, game_object_name: &str) -> DataResult<TagSet> {
        self.handle
            .block_on(self.get_game_object_tags(game_object_name))
    }

    pub fn get_game_object_tags_for_prefab_blocking(
        &self,
        prefab_type_name: &str,
    ) -> DataResult<TagSet> {
        self.handle
            .block_on(self.get_game_object_tags_for_prefab(prefab_type_name))
    }

    pub fn get_counter_weight_blocking(
        &self,
        attacker_tags: &[String],
        target_tags: &[String],
    ) -> DataResult<f64> {
        self.handle
            .block_on(self.get_counter_weight(attacker_tags, target_tags))
    }
}

/// The row name a prefab type is stored under (`PascalCase` to `snake_case`). game_objects and
/// magics share one name space, so this is also how a prefab is matched to the magic that
/// creates it.
pub fn to_game_object_name(prefab_type_name: &str) -> String {
    let mut name = String::with_capacity(prefab_type_name.len() + 4);
    for (index, c) in prefab_type_name.chars().enumerate() {
        if c.is_uppercase() && index > 0 {
            name.push('_');
        }
        name.extend(c.to_lowercase());
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_cases_prefab_names() {
        assert_eq!(to_game_object_name("Fireball"), "fireball");
        assert_eq!(to_game_object_name("PveVineColony"), "pve_vine_colony");
        assert_eq!(to_game_object_name("WindTotem"), "wind_totem");
    }

    #[test]
    fn counter_weight_key_ignores_order_and_duplicates() {
        let a = CounterWeightKey {
            attacker_tags: ["x", "y", "x"].iter().map(|s| s.to_string()).collect(),
            target_tags: ["z"].iter().map(|s| s.to_string()).collect(),
        };
        let b = CounterWeightKey {
            attacker_tags: ["y", "x"].iter().map(|s| s.to_string()).collect(),
            target_tags: ["z", "z"].iter().map(|s| s.to_string()).collect(),
        };
        assert_eq!(a, b);
    }
}
