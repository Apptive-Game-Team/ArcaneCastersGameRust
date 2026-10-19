//! Port of `J/game/domain/object/prefab/implement/misc/third/EvilEntPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::evil_ent_mob::EvilEntMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct EvilEntPrefabInitializer;

impl PrefabInitializer for EvilEntPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::EvilEnt
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::EvilEnt);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(EvilEntMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            p.float_value(ParameterKey::ProjectileSpeed),
            p.int_value(ParameterKey::SubDamage),
            p.float_value(ParameterKey::SubAttackRange),
            p.float_value(ParameterKey::SubAttackInterval),
            p.float_value(ParameterKey::PullMassLimit),
        ));
        // A world tree spirit burnt through by the hellfire dimension: it keeps the nature it grew
        // from and carries the fire that dried it out.
        game_object.set_elements([ElementType::Nature, ElementType::Fire]);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::prefab::implement::misc::test_support::{
        context_with, first_component, initialized,
    };
    use crate::game::domain::parameters::MapParameterSource;

    #[test]
    fn builds_a_ranged_nature_fire_ent_from_the_evil_ent_parameters() {
        let mut source = MapParameterSource::new();
        for (parameter, value) in [
            ("mass", 10.0),
            ("radius", 1.2),
            ("hp", 180.0),
            ("speed", 0.45),
            ("damage", 9.0),
            ("attack_interval", 1.8),
            ("attack_range", 5.0),
            ("projectile_speed", 14.0),
            ("sub_damage", 28.0),
            ("sub_attack_range", 6.0),
            ("sub_attack_interval", 12.0),
            ("pull_mass_limit", 5.0),
        ] {
            source.insert("evil_ent", parameter, value);
        }
        let context = context_with(source);

        let ent = initialized(&context, &EvilEntPrefabInitializer);

        let rigid_body = first_component::<RigidBody>(&ent).expect("has a RigidBody");
        assert_eq!(rigid_body.get_mass(), 10);
        assert!(first_component::<ZPhysics>(&ent).is_some());
        assert!(first_component::<CommonEffectReceiver>(&ent).is_some());

        let mob = first_component::<EvilEntMob>(&ent).expect("has an EvilEntMob");
        assert_eq!(mob.get_max_hp(), 180);
        assert_eq!(mob.get_speed().borrow().total(), 0.45);
        assert_eq!(mob.get_damage(), 9);
        assert_eq!(mob.get_projectile_speed(), 14.0);
        assert_eq!(mob.get_sub_damage(), 28);
        assert_eq!(mob.get_sub_attack_range(), 6.0);
        assert_eq!(mob.get_sub_attack_interval(), 12.0);
        assert_eq!(mob.get_pull_mass_limit(), 5.0);

        let collider = ent
            .get_first_circle_collider()
            .expect("has a circle collider");
        assert_eq!(collider.as_circle().expect("a circle").get_radius(), 1.2);
        assert!(!collider.is_trigger());

        // set_element is additive, so the ent keeps both halves of what it is.
        assert!(ent.get_element().native_has(ElementType::Nature));
        assert!(ent.get_element().native_has(ElementType::Fire));
    }
}
