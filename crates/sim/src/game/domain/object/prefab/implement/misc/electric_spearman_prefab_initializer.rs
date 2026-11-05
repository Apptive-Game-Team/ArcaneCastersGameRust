//! 비전 보병과 같은 지상 단일 근접 공격을 사용하는 전기 창병.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
use crate::game::domain::object::component::effect::receiver::lightning_summon_effect_receiver::LightningSummonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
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
pub struct ElectricSpearmanPrefabInitializer;

impl PrefabInitializer for ElectricSpearmanPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricSpearman
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let stats = context
            .get_parameters()
            .object(GameObjectKey::ElectricSpearman);
        game_object.add_component(RigidBody::new(
            game_object,
            stats.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            stats.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(AttackMob::new(
            game_object,
            stats.int_value(ParameterKey::Hp),
            stats.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            stats.int_value(ParameterKey::Damage),
            stats.float_value(ParameterKey::AttackInterval),
            stats.float_value(ParameterKey::AttackRange),
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(ElectricDeathEnergy::new(game_object));
        game_object.add_component(LightningSummonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::magic_registry::MagicRegistry;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
    use crate::game::domain::object::component::test_support::TestMob;
    use crate::game::domain::object::game_object::GameObject;
    use crate::game::domain::object::prefab::implement::misc::test_support::context_with;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;
    use crate::game::service::system::game_object_add_remote_system::GameObjectAddRemoteSystem;
    use crate::game::service::system::game_system::GameSystem;
    use std::rc::Rc;

    fn context() -> Rc<GameContext> {
        let mut source = MapParameterSource::new();
        for (key, value) in [
            ("hp", 306.0),
            ("damage", 77.0),
            ("speed", 1.82),
            ("attack_interval", 1.0 / 1.10),
            ("attack_range", 0.5),
            ("radius", 0.35),
            ("mass", 2.0),
            ("quantity", 1.0),
            ("mana_cost", 35.0),
        ] {
            source.insert("electric_spearman", key, value);
        }
        let context = context_with(source);
        context.set_delta_time(0.05);
        context
    }

    fn spawn(context: &GameContext) -> GameObjectRef {
        let registry = MagicRegistry::standard();
        let magic = registry.get_bean("electric_spearman").unwrap();
        assert!(!magic.as_object_summoning().unwrap().summons_airborne());
        magic.run(context, Master::LeftPlayer, Vector3::new(5.0, 3.0, 5.0));
        GameObjectAddRemoteSystem.update(context);
        let objects = context.get_game_objects();
        assert_eq!(objects.len(), 1);
        objects[0].clone()
    }

    fn target(context: &GameContext, height: f32) -> (GameObjectRef, Rc<TestMob>) {
        let object = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(5.4, height, 5.0),
            context,
        );
        object.set_status(Status::Idle);
        object.add_collider(CircleCollider::new(&object, 0.35, false));
        let mob = TestMob::new(&object, 10_000, 0.0);
        object.add_component_immediately(mob.clone());
        (object, mob)
    }

    #[test]
    fn registry_spawns_one_ground_lightning_melee_unit() {
        let context = context();
        let object = spawn(&context);
        assert_eq!(object.get_type(), PrefabType::ElectricSpearman);
        assert_eq!(object.get_position().y, 0.0);
        assert_eq!(object.element_total().len(), 1);
        assert!(object.element_total().contains(&ElementType::Lightning));
        assert!(object.has_component::<ElectricDeathEnergy>());
        assert!(object.has_component::<LightningSummonEffectReceiver>());
        assert!(!object.get_component::<ZPhysics>().unwrap().is_aerial());
        assert_eq!(object.get_component::<dyn Mob>().unwrap().get_hp(), 306);
        let mob = object.get_component::<AttackMob>().unwrap();
        assert!(
            (mob.as_behavior_mob().get_attack_interval().borrow().total() - 1.0 / 1.10).abs()
                < 0.00001
        );
    }

    #[test]
    fn rejects_air_targets_and_repeats_single_target_stabs_at_the_configured_rate() {
        let context = context();
        let object = spawn(&context);
        let attack = object.get_component::<AttackMob>().unwrap();
        let behavior = attack.as_behavior_mob();
        let (flying, flying_hp) = target(&context, 3.0);
        assert!(!behavior.is_valid_target(Some(&flying)));
        let (ground, ground_hp) = target(&context, 0.0);
        let (_, bystander_hp) = target(&context, 0.0);
        assert!(behavior.is_valid_target(Some(&ground)));
        behavior.take_target(ground);
        behavior.set_attack();
        for _ in 0..200 {
            Component::update(attack.as_ref());
        }
        let hits = (10_000 - ground_hp.get_hp()) / 77;
        assert!((10..=11).contains(&hits), "10 seconds produced {hits} hits");
        assert_eq!((10_000 - ground_hp.get_hp()) % 77, 0);
        assert_eq!(flying_hp.get_hp(), 10_000);
        assert_eq!(bystander_hp.get_hp(), 10_000);
    }
}
