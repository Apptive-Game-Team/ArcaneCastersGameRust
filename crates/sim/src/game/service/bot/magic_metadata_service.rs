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

    /// Clears the memoised tag data, including the repository's, so an admin edit to the tag
    /// tables takes effect without a restart.
    pub fn invalidate_cache(&self) {
        self.cache().clear();
        self.tag_catalog.invalidate_cache();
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
    }

    impl TagCatalog for CountingCatalog {
        fn get_magic_tags(&self, magic_id: i64) -> Result<TagSet, TagLookupError> {
            self.lookups.fetch_add(1, Ordering::SeqCst);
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
    fn invalidating_clears_its_own_cache_and_the_catalogs() {
        let catalog = Arc::new(CountingCatalog::default());
        let service = MagicMetadataService::new(catalog.clone());
        service.get_magic_tags(7).unwrap();

        service.invalidate_cache();
        service.get_magic_tags(7).unwrap();

        assert_eq!(catalog.lookups.load(Ordering::SeqCst), 2);
        assert_eq!(catalog.invalidations.load(Ordering::SeqCst), 1);
    }
}
