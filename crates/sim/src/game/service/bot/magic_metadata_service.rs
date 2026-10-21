//! Port of `J/game/service/MagicMetadataService.java`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::game::service::bot::tag_catalog::{TagCatalog, TagLookupError, TagSet};

/// Memoises each magic's tags. Shared by every session's bot, so it is `Send + Sync`.
pub struct MagicMetadataService {
    tag_catalog: Arc<dyn TagCatalog>,
    magic_tags_cache: Mutex<HashMap<i64, TagSet>>,
}

impl MagicMetadataService {
    pub fn new(tag_catalog: Arc<dyn TagCatalog>) -> Self {
        Self {
            tag_catalog,
            magic_tags_cache: Mutex::new(HashMap::new()),
        }
    }

    fn cache(&self) -> MutexGuard<'_, HashMap<i64, TagSet>> {
        self.magic_tags_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A failed lookup is not cached, as `computeIfAbsent` caches nothing when the mapping
    /// function throws.
    pub fn get_magic_tags(&self, magic_id: i64) -> Result<TagSet, TagLookupError> {
        if let Some(tags) = self.cache().get(&magic_id) {
            return Ok(tags.clone());
        }
        let tags = self.tag_catalog.get_magic_tags(magic_id)?;
        self.cache().insert(magic_id, tags.clone());
        Ok(tags)
    }

    /// Reloads the memoised tag data, the catalog's first, so an admin edit to the tag tables
    /// takes effect without a restart and the next bot think still answers from memory. Every
    /// magic is read before the cache is swapped, so a failed reload keeps the old values.
    pub fn invalidate_cache(&self) {
        self.tag_catalog.invalidate_cache();
        let magic_ids: Vec<i64> = self.cache().keys().copied().collect();
        let mut reloaded = HashMap::new();
        for magic_id in magic_ids {
            match self.tag_catalog.get_magic_tags(magic_id) {
                Ok(tags) => {
                    reloaded.insert(magic_id, tags);
                }
                Err(failure) => {
                    tracing::error!("[Tag] reload of magic {magic_id} failed: {failure}");
                    return;
                }
            }
        }
        *self.cache() = reloaded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use std::collections::BTreeSet;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct CountingCatalog {
        lookups: AtomicUsize,
        invalidations: AtomicUsize,
        failing: std::sync::atomic::AtomicBool,
    }

    impl TagCatalog for CountingCatalog {
        fn get_magic_tags(&self, magic_id: i64) -> Result<TagSet, TagLookupError> {
            self.lookups.fetch_add(1, Ordering::SeqCst);
            if self.failing.load(Ordering::SeqCst) {
                return Err(TagLookupError("database down".into()));
            }
            Ok(Arc::new(BTreeSet::from([format!("tag_{magic_id}")])))
        }
        fn get_game_object_tags(&self, _: PrefabType) -> Result<TagSet, TagLookupError> {
            Ok(Arc::default())
        }
        fn get_counter_weight(
            &self,
            _: &BTreeSet<String>,
            _: &BTreeSet<String>,
        ) -> Result<f64, TagLookupError> {
            Ok(0.0)
        }
        fn invalidate_cache(&self) {
            self.invalidations.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn looks_a_magic_up_once() {
        let catalog = Arc::new(CountingCatalog::default());
        let service = MagicMetadataService::new(catalog.clone());

        assert!(service.get_magic_tags(7).unwrap().contains("tag_7"));
        service.get_magic_tags(7).unwrap();

        assert_eq!(catalog.lookups.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn invalidating_reloads_the_cached_magics_and_invalidates_the_catalog() {
        let catalog = Arc::new(CountingCatalog::default());
        let service = MagicMetadataService::new(catalog.clone());
        service.get_magic_tags(7).unwrap();

        service.invalidate_cache();
        // The reload itself read magic 7 again; the next bot think does not.
        assert_eq!(catalog.lookups.load(Ordering::SeqCst), 2);
        service.get_magic_tags(7).unwrap();

        assert_eq!(catalog.lookups.load(Ordering::SeqCst), 2);
        assert_eq!(catalog.invalidations.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_reload_keeps_the_tags_loaded_before() {
        let catalog = Arc::new(CountingCatalog::default());
        let service = MagicMetadataService::new(catalog.clone());
        service.get_magic_tags(7).unwrap();

        catalog.failing.store(true, Ordering::SeqCst);
        service.invalidate_cache();

        assert!(service.get_magic_tags(7).unwrap().contains("tag_7"));
        assert_eq!(catalog.lookups.load(Ordering::SeqCst), 2);
    }
}
