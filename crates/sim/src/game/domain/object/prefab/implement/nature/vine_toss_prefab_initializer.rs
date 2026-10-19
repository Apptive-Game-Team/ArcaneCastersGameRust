//! Port of `J/game/domain/object/prefab/implement/nature/VineTossPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::vine_toss::VineToss;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug, Default)]
pub struct VineTossPrefabInitializer;

impl PrefabInitializer for VineTossPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::VineToss
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_element(ElementType::Nature);
        game_object.add_component_immediately(VineToss::new(game_object));
    }
}
