//! Port of `J/game/domain/object/prefab/implement/terrain/RiverBridgePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// One 1 by 1 cell of the river map. It carries no components, collider or hp, so nothing can
/// target, damage or collide with it and it never expires. It exists only so that the client,
/// which draws what it is told, learns where the cell is. Where water stops ground bodies is
/// decided by `Terrain`, not by this object.
#[derive(Debug, Default)]
pub struct RiverBridgePrefabInitializer;

impl PrefabInitializer for RiverBridgePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RiverBridge
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_element(ElementType::None);
    }
}
