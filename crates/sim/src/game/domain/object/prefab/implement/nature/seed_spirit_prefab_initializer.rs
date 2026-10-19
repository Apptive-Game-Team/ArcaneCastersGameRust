//! Port of `J/game/domain/object/prefab/implement/nature/SeedSpiritPrefabInitializer.java`.

use super::leaf_slime_prefab_initializer::LeafSlimePrefabInitializer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

/// `LeafSlimePrefabInitializer` reading the `SEED_SPIRIT` parameters. Java passes
/// `PrefabType.LeafSlime` to the superclass constructor, so `prefab_type` stays `LeafSlime`.
#[derive(Debug, Default)]
pub struct SeedSpiritPrefabInitializer;

impl PrefabInitializer for SeedSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::LeafSlime
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        LeafSlimePrefabInitializer::with_game_object_key(GameObjectKey::SeedSpirit)
            .initialize(game_object);
    }
}
