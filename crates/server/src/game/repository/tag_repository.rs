//! `TagRepository` as the bot's [`TagCatalog`]. The memoisation lives in `ac-data`'s repository,
//! which this forwards to.

use std::collections::BTreeSet;
use std::sync::Arc;

use ac_data::game::tag_repository::TagRepository;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::service::bot::tag_catalog::{TagCatalog, TagLookupError, TagSet};

pub struct DatabaseTagCatalog {
    repository: Arc<TagRepository>,
}

impl DatabaseTagCatalog {
    pub fn new(repository: Arc<TagRepository>) -> Self {
        Self { repository }
    }
}

fn lookup_error(error: ac_data::DataError) -> TagLookupError {
    TagLookupError(error.to_string())
}

impl TagCatalog for DatabaseTagCatalog {
    fn get_magic_tags(&self, magic_id: i64) -> Result<TagSet, TagLookupError> {
        self.repository
            .get_magic_tags_blocking(magic_id)
            .map_err(lookup_error)
    }

    fn get_game_object_tags(&self, prefab_type: PrefabType) -> Result<TagSet, TagLookupError> {
        self.repository
            .get_game_object_tags_for_prefab_blocking(prefab_type.name())
            .map_err(lookup_error)
    }

    fn get_counter_weight(
        &self,
        attacker_tags: &BTreeSet<String>,
        target_tags: &BTreeSet<String>,
    ) -> Result<f64, TagLookupError> {
        let attacker: Vec<String> = attacker_tags.iter().cloned().collect();
        let target: Vec<String> = target_tags.iter().cloned().collect();
        self.repository
            .get_counter_weight_blocking(&attacker, &target)
            .map_err(lookup_error)
    }

    fn invalidate_cache(&self) {
        self.repository.invalidate_cache();
    }
}
