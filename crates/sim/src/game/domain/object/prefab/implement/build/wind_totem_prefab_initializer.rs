//! Port of `J/game/domain/object/prefab/implement/build/WindTotemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::build::wind_push_component::WindPushComponent;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct WindTotemPrefabInitializer;

impl PrefabInitializer for WindTotemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WindTotem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::WindTotem);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));

        game_object.add_component(DummyMob::new(game_object, p.int_value(ParameterKey::Hp)));
        game_object.add_component(WindPushComponent::new(
            game_object,
            p.float_value(ParameterKey::PushForce),
            Vector3::new(
                p.float_value(ParameterKey::PushRangeX),
                p.float_value(ParameterKey::PushRangeY),
                p.float_value(ParameterKey::PushRangeZ),
            ),
        ));

        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            (p.double_value(ParameterKey::Hp) * p.double_value(ParameterKey::AttackInterval)
                / p.double_value(ParameterKey::Damage)) as i32 as f32,
        ));
        game_object.set_element(ElementType::Wind);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
