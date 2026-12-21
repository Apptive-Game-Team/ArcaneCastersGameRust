//! Port of `J/game/domain/object/prefab/implement/rock/BoulderStrikePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::boulder_strike_shot::{
    BoulderStrikeConfig, BoulderStrikeShot,
};
use crate::game::domain::object::component::magic::shot::ShotConfig;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

const KNOCKBACK_DURATION: f32 = 0.65;

#[derive(Debug, Default)]
pub struct BoulderStrikePrefabInitializer;

impl PrefabInitializer for BoulderStrikePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::BoulderStrike
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let strike_parameters = context
            .get_parameters()
            .object(GameObjectKey::BoulderStrike);
        game_object.add_collider(CircleCollider::new(
            game_object,
            strike_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Rock);
        game_object.set_element(ElementType::Wind);
        game_object.add_component(BoulderStrikeShot::new(
            game_object,
            BoulderStrikeConfig {
                shot: ShotConfig {
                    damage: strike_parameters.int_value(ParameterKey::Damage),
                    speed: strike_parameters.float_value(ParameterKey::Speed),
                    range: strike_parameters.shot_range(),
                },
                collision_damage: strike_parameters.int_value(ParameterKey::SubDamage),
                knockback_speed: strike_parameters.float_value(ParameterKey::PushForce),
                knockback_duration: KNOCKBACK_DURATION,
            },
        ));
    }
}
