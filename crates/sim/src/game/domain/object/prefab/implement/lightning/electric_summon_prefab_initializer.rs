//! Port of `J/game/domain/object/prefab/implement/lightning/ElectricSummonPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::spawner::Spawner;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct ElectricSummonPrefabInitializer;

impl PrefabInitializer for ElectricSummonPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricSummon
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let build_parameters = context
            .get_parameters()
            .object(GameObjectKey::ElectricSummon);
        game_object.add_collider(CircleCollider::new(
            game_object,
            build_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component_immediately(Spawner::new(
            game_object,
            build_parameters.int_value(ParameterKey::Hp),
            PrefabType::ElectricSlime,
        ));
    }
}
