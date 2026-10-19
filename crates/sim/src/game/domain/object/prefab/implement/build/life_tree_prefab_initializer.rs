//! Port of `J/game/domain/object/prefab/implement/build/LifeTreePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::simple::totem::Totem;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct LifeTreePrefabInitializer;

impl PrefabInitializer for LifeTreePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::LifeTree
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::LifeTree);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.add_component_immediately(Totem::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::EffectRadius),
            TargetMask::Ground.bit(),
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component_immediately(TimedSelfDestroyer::new(
            game_object,
            p.int_value(ParameterKey::Duration) as f32,
        ));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
