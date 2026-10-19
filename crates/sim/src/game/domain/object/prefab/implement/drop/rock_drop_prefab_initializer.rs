//! Port of `J/game/domain/object/prefab/implement/drop/RockDropPrefabInitializer.java`.

use super::abstract_drop_prefab_initializer::AbstractDropPrefabInitializer;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug)]
pub struct RockDropPrefabInitializer(AbstractDropPrefabInitializer);

impl RockDropPrefabInitializer {
    pub fn new() -> Self {
        Self(AbstractDropPrefabInitializer::new(ElementType::Rock))
    }
}

impl Default for RockDropPrefabInitializer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrefabInitializer for RockDropPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.0.prefab_type()
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        self.0.initialize(game_object);
    }
}
