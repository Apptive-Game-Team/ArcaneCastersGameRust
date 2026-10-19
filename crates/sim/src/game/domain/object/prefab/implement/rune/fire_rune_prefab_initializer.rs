//! Port of `J/game/domain/object/prefab/implement/rune/FireRunePrefabInitializer.java`.

use super::abstract_rune_prefab_initializer::AbstractRunePrefabInitializer;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug)]
pub struct FireRunePrefabInitializer(AbstractRunePrefabInitializer);

impl FireRunePrefabInitializer {
    pub fn new() -> Self {
        Self(AbstractRunePrefabInitializer::new(ElementType::Fire))
    }
}

impl Default for FireRunePrefabInitializer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrefabInitializer for FireRunePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.0.prefab_type()
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        self.0.initialize(game_object);
    }
}
