//! Port of `J/game/domain/object/prefab/implement/explode/WaterExplodePrefabInitializer.java`.

use super::abstract_explode_prefab_initializer::AbstractExplodePrefabInitializer;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug)]
pub struct WaterExplodePrefabInitializer(AbstractExplodePrefabInitializer);

impl WaterExplodePrefabInitializer {
    pub fn new() -> Self {
        Self(AbstractExplodePrefabInitializer::new(ElementType::Water))
    }
}

impl Default for WaterExplodePrefabInitializer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrefabInitializer for WaterExplodePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.0.prefab_type()
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        self.0.initialize(game_object);
    }
}
