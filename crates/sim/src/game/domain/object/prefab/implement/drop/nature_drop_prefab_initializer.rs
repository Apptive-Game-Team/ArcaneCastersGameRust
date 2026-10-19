//! Port of `J/game/domain/object/prefab/implement/drop/NatureDropPrefabInitializer.java`.

use super::abstract_drop_prefab_initializer::AbstractDropPrefabInitializer;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug)]
pub struct NatureDropPrefabInitializer(AbstractDropPrefabInitializer);

impl NatureDropPrefabInitializer {
    pub fn new() -> Self {
        Self(AbstractDropPrefabInitializer::new(ElementType::Nature))
    }
}

impl Default for NatureDropPrefabInitializer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrefabInitializer for NatureDropPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.0.prefab_type()
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        self.0.initialize(game_object);
    }
}
