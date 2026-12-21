//! Port of `J/game/domain/object/prefab/implement/rock/RockRollingPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::rolling_rock::RollingRock;
use crate::game::domain::object::component::magic::shot::ShotConfig;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct RockRollingPrefabInitializer;

impl PrefabInitializer for RockRollingPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RockRolling
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::RockRolling);
        let radius = shoot_parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Rock);
        game_object.add_component_immediately(RollingRock::new(
            game_object,
            ShotConfig {
                damage: shoot_parameters.int_value(ParameterKey::Damage),
                speed: shoot_parameters.float_value(ParameterKey::Speed),
                range: shoot_parameters.shot_range(),
            },
            radius,
        ));
    }
}
