//! Port of `J/game/domain/object/prefab/implement/misc/MeteorShowerPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::meteor_shower::MeteorShower;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct MeteorShowerPrefabInitializer;

impl PrefabInitializer for MeteorShowerPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MeteorShower
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component_immediately(MeteorShower::new(
            game_object,
            parameters
                .object(GameObjectKey::MeteorShower)
                .float_value(ParameterKey::Radius),
            parameters
                .object(GameObjectKey::MeteorDrop)
                .int_value(ParameterKey::Damage),
        ));
    }
}
