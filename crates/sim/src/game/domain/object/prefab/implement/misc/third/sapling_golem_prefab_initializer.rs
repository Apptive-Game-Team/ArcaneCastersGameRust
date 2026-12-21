//! 씨앗 정령에서 자라난 중간 단계 골렘.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::component::self_healer::SelfHealer;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct SaplingGolemPrefabInitializer;

impl PrefabInitializer for SaplingGolemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::SaplingGolem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::SaplingGolem);
        game_object.add_component(RigidBody::new(
            game_object,
            p.int_value_or_default(ParameterKey::Mass, 3),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            context.get_parameters().get_value_or_default(
                GameObjectKey::SaplingGolem,
                ParameterKey::Radius,
                0.5,
            ) as f32,
            false,
        ));
        game_object.add_component(MeleeAttackMob::new(
            game_object,
            p.int_value_or_default(ParameterKey::Hp, 200),
            context.get_parameters().get_value_or_default(
                GameObjectKey::SaplingGolem,
                ParameterKey::Speed,
                0.5,
            ) as f32,
            TargetMask::Ground.bit(),
            p.int_value_or_default(ParameterKey::Damage, 30),
            context.get_parameters().get_value_or_default(
                GameObjectKey::SaplingGolem,
                ParameterKey::AttackInterval,
                1.0,
            ) as f32,
        ));
        game_object.add_component(SelfHealer::new(
            game_object,
            p.int_value_or_default(ParameterKey::HealAmount, 10),
            context.get_parameters().get_value_or_default(
                GameObjectKey::SaplingGolem,
                ParameterKey::HealInterval,
                1.0,
            ) as f32,
            ElementType::Nature,
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::prefab::implement::misc::test_support::{
        context_with, initialized,
    };
    use crate::game::domain::parameters::MapParameterSource;

    #[test]
    fn sapling_heals_ten_per_second_up_to_its_max_hp() {
        let context = context_with(MapParameterSource::new());
        context.set_delta_time(1.01);
        let object = initialized(&context, &SaplingGolemPrefabInitializer);
        object.flush_components();
        let mob = object.get_component::<dyn Mob>().unwrap();
        let healer = object.get_component::<SelfHealer>().unwrap();
        assert_eq!(mob.get_max_hp(), 200);
        mob.apply_damage(AttackInfo::new(15, ElementType::None));
        healer.update();
        assert_eq!(mob.get_hp(), 195);
        healer.update();
        assert_eq!(mob.get_hp(), 200);
    }
}
