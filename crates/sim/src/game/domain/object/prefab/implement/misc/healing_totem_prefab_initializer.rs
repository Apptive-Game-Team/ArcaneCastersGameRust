//! Port of `J/game/domain/object/prefab/implement/misc/HealingTotemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::item::Item;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::simple::totem::Totem;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct HealingTotemPrefabInitializer;

impl PrefabInitializer for HealingTotemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::HealingTotem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::HealingTotem);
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
        game_object.add_component(Item::new(game_object));
        game_object.set_elements([ElementType::Nature, ElementType::Water]);
        game_object.add_component_immediately(TimedSelfDestroyer::new(
            game_object,
            p.int_value(ParameterKey::Duration) as f32,
        ));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
