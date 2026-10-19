//! Port of `J/game/domain/object/prefab/implement/misc/TowerbackPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::simple::tower::Tower;
use crate::game::domain::object::component::mob::statemachine::attacker::attack_mob::AttackMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct TowerbackPrefabInitializer;

impl PrefabInitializer for TowerbackPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Towerback
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::Towerback);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.set_element(ElementType::Rock);
        game_object.add_component(AttackMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::SubSpeed),
            TargetMask::Ground.bit(),
            p.int_value(ParameterKey::SubDamage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::SubAttackRange),
        ));
        // The 0.2 selects Java's `Tower(go, damage, mask, attackDuration, attackInterval, attackRange)`.
        game_object.add_component(Tower::new_with_duration(
            game_object,
            p.int_value(ParameterKey::Damage),
            TargetMask::Air.bit(),
            0.2,
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
        ));
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
