//! Port of `J/game/domain/object/prefab/implement/subprefab/MeteorDropPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug, Default)]
pub struct MeteorDropPrefabInitializer;

impl PrefabInitializer for MeteorDropPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MeteorDrop
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
    }
}
