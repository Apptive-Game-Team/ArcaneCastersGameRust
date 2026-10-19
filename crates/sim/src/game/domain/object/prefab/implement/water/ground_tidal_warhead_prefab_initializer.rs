//! Port of `J/game/domain/object/prefab/implement/water/GroundTidalWarheadPrefabInitializer.java`.

use super::tidal_warhead_prefab_initializer::TidalWarheadPrefabInitializer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// Same body as `TidalWarheadPrefabInitializer` under the `GroundTidalWarhead` prefab type.
#[derive(Debug, Default)]
pub struct GroundTidalWarheadPrefabInitializer;

impl PrefabInitializer for GroundTidalWarheadPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::GroundTidalWarhead
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        TidalWarheadPrefabInitializer::initialize_warhead(game_object);
    }
}
