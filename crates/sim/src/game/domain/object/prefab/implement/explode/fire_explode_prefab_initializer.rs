//! Port of `J/game/domain/object/prefab/implement/explode/FireExplodePrefabInitializer.java`.

use super::abstract_explode_prefab_initializer::AbstractExplodePrefabInitializer;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug)]
pub struct FireExplodePrefabInitializer(AbstractExplodePrefabInitializer);

impl FireExplodePrefabInitializer {
    pub fn new() -> Self {
        Self(AbstractExplodePrefabInitializer::new(ElementType::Fire))
    }
}

impl Default for FireExplodePrefabInitializer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrefabInitializer for FireExplodePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.0.prefab_type()
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        self.0.initialize(game_object);
    }
}
