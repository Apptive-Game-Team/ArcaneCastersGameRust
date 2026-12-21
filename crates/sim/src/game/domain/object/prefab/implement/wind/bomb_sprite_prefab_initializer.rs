//! Port of `J/game/domain/object/prefab/implement/wind/BombSpritePrefabInitializer.java`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::statemachine::attacker::bomb_sprite_mob::BombSpriteMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct BombSpritePrefabInitializer;

impl PrefabInitializer for BombSpritePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::BombSprite
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let sprite_parameters = context.get_parameters().object(GameObjectKey::BombSprite);

        game_object.add_component(RigidBody::new(
            game_object,
            sprite_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::with_hover(
            game_object,
            sprite_parameters.spawn_height_or(AERIAL_MOB_INIT_HEIGHT),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            sprite_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(BombSpriteMob::new(
            game_object,
            sprite_parameters.int_value(ParameterKey::Hp),
            sprite_parameters.float_value(ParameterKey::Speed),
            sprite_parameters.float_value(ParameterKey::AttackInterval),
            sprite_parameters.float_value(ParameterKey::AttackRange),
        ));
        game_object.add_component(CommonEffectReceiver::new(game_object));
        game_object.set_element(ElementType::Wind);
    }
}
