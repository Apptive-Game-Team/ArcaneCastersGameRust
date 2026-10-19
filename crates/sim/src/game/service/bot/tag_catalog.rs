//! The `TagRepository` lookups the bot reads (`J/game/repository/TagRepository.java`), as a trait.
//!
//! `ac-data`'s tag repository implements it. Java memoises every lookup inside the repository
//! because the bot scores every affordable card against every visible enemy 2.5 times a second;
//! the implementation must keep that cache (and clear it in `invalidate_cache`), because the
//! evaluator here calls straight through.
//!
//! The lookups return `Result` where Java lets an unchecked exception escape: the counter
//! evaluator catches that failure and scores neutral, so the failure has to be representable.

use std::collections::BTreeSet;
use std::sync::Arc;

use thiserror::Error;

use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// A set of tag names, shared so a memoising implementation hands it out without copying.
pub type TagSet = Arc<BTreeSet<String>>;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("tag lookup failed: {0}")]
pub struct TagLookupError(pub String);

pub trait TagCatalog: Send + Sync {
    /// `getMagicTags(magicId)`.
    fn get_magic_tags(&self, magic_id: i64) -> Result<TagSet, TagLookupError>;

    /// `getGameObjectTags(PrefabType)`.
    fn get_game_object_tags(&self, prefab_type: PrefabType) -> Result<TagSet, TagLookupError>;

    /// `getCounterWeight(attackerTags, targetTags)`: the sum of the `tag_counter_rules` weights
    /// that match any attacker tag against any target tag. A pure function of the two sets.
    fn get_counter_weight(
        &self,
        attacker_tags: &BTreeSet<String>,
        target_tags: &BTreeSet<String>,
    ) -> Result<f64, TagLookupError>;

    /// `invalidateCache()`.
    fn invalidate_cache(&self);
}

/// `TagRepository.toGameObjectName`: the snake_case `game_objects.name` of a prefab.
pub fn to_game_object_name(prefab_type: PrefabType) -> String {
    let name = prefab_type.name();
    let mut builder = String::with_capacity(name.len() + 4);
    for (index, c) in name.chars().enumerate() {
        if c.is_uppercase() && index > 0 {
            builder.push('_');
        }
        builder.extend(c.to_lowercase());
    }
    builder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_prefab_in_snake_case() {
        assert_eq!(to_game_object_name(PrefabType::SeedSpirit), "seed_spirit");
        assert_eq!(to_game_object_name(PrefabType::Player), "player");
        assert_eq!(to_game_object_name(PrefabType::FireSlime), "fire_slime");
    }
}
