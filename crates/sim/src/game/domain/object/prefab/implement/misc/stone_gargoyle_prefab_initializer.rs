use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::thunder_bird_mob::ThunderBirdMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

const RETURN_VELOCITY: f32 = 3.0;

#[derive(Debug, Default)]
pub struct StoneGargoylePrefabInitializer;

impl PrefabInitializer for StoneGargoylePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::StoneGargoyle
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::StoneGargoyle);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::with_hover_velocity(
            game_object,
            AERIAL_MOB_INIT_HEIGHT,
            RETURN_VELOCITY,
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(ThunderBirdMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
        ));
        game_object.set_element(ElementType::Rock);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::game::domain::magic::implement::spawn::stone_gargoyle_magic::STONE_GARGOYLE_MAGIC;
    use crate::game::domain::magic::magic::Magic;
    use crate::game::domain::magic::magic_registry::MagicRegistry;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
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
    use crate::game::service::system::physic_system::PhysicSystem;

    fn context() -> Rc<GameContext> {
        let mut source = MapParameterSource::new();
        for (name, hp, interval, range, speed, radius) in [
            ("stone_gargoyle", 240.0, 1.5, 0.6, 2.0, 0.5),
            ("thunder_bird", 100.0, 3.0, 4.0, 1.5, 0.3),
        ] {
            for (parameter, value) in [
                ("hp", hp),
                ("damage", 50.0),
                ("attack_interval", interval),
                ("attack_range", range),
                ("speed", speed),
                ("radius", radius),
                ("mass", 1.0),
                ("quantity", 1.0),
            ] {
                source.insert(name, parameter, value);
            }
        }
        let context = context_with(source);
        context.set_delta_time(0.05);
        context
    }

    fn spawn(context: &GameContext, prefab: PrefabType) -> GameObjectRef {
        let object = context.spawn(
            Master::LeftPlayer,
            prefab,
            Vector3::new(5.0, AERIAL_MOB_INIT_HEIGHT, 5.0),
        );
        GameObjectAddRemoteSystem.update(context);
        object
    }

    fn target(context: &GameContext, height: f32) -> (GameObjectRef, Rc<TestMob>) {
        let object = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(6.2, height, 5.0),
            context,
        );
        object.set_status(Status::Idle);
        object.add_collider(CircleCollider::new(&object, 0.5, false));
        let mob = TestMob::new(&object, 10_000, 0.0);
        object.add_component_immediately(mob.clone());
        context
            .get_game_session_data()
            .push_game_object(object.clone());
        (object, mob)
    }

    fn tick(context: &GameContext, object: &GameObject, physics: &mut PhysicSystem) {
        object.update();
        physics.update(context);
    }

    #[test]
    fn registered_magic_spawns_one_rock_flyer_at_hover_height() {
        let context = context();
        assert!(
            MagicRegistry::standard()
                .get_bean("stone_gargoyle")
                .is_some()
        );
        STONE_GARGOYLE_MAGIC.run(&context, Master::LeftPlayer, Vector3::new(5.0, 0.0, 5.0));
        GameObjectAddRemoteSystem.update(&context);
        let objects = context.get_game_objects();
        assert_eq!(objects.len(), 1);
        let object = &objects[0];
        assert_eq!(object.get_type(), PrefabType::StoneGargoyle);
        assert_eq!(object.get_position().y, AERIAL_MOB_INIT_HEIGHT);
        assert!(object.element_total().contains(&ElementType::Rock));
        assert!(!object.element_total().contains(&ElementType::Lightning));
        assert!(object.get_component::<ZPhysics>().unwrap().is_aerial());
        assert!(!object.has_component::<ElectricDeathEnergy>());
        assert_eq!(object.get_component::<dyn Mob>().unwrap().get_hp(), 240);
    }

    #[test]
    fn ignores_flying_targets_and_dives_onto_ground_targets() {
        let context = context();
        let object = spawn(&context, PrefabType::StoneGargoyle);
        let (_, flying) = target(&context, AERIAL_MOB_INIT_HEIGHT);
        let mut physics = PhysicSystem::new();
        for _ in 0..160 {
            tick(&context, &object, &mut physics);
        }
        assert_eq!(flying.get_hp(), 10_000);
        assert_eq!(object.get_position().y, AERIAL_MOB_INIT_HEIGHT);

        let (ground_object, ground) = target(&context, 0.0);
        let mut lowest_height = AERIAL_MOB_INIT_HEIGHT;
        for _ in 0..200 {
            tick(&context, &object, &mut physics);
            lowest_height = lowest_height.min(object.get_position().y);
            if ground.get_hp() < 10_000 {
                break;
            }
        }
        assert!(ground.get_hp() < 10_000);
        assert!(lowest_height < 2.0);
        assert!(
            object
                .get_position()
                .grounded()
                .distance(ground_object.get_position())
                < 1.6
        );
        assert_eq!(flying.get_hp(), 10_000);
        assert!(object.get_component::<ZPhysics>().unwrap().can_hover());
    }

    fn strike_times(prefab: PrefabType) -> Vec<f32> {
        let context = context();
        let object = spawn(&context, prefab);
        let (_, target) = target(&context, 0.0);
        let mut physics = PhysicSystem::new();
        let mut hp = target.get_hp();
        let mut strikes = Vec::new();
        let mut returned_to_hover = false;
        for frame in 1..=500 {
            tick(&context, &object, &mut physics);
            if !strikes.is_empty() && object.get_position().y == AERIAL_MOB_INIT_HEIGHT {
                returned_to_hover = true;
            }
            if target.get_hp() != hp {
                assert!(hp - target.get_hp() > 0);
                strikes.push(frame as f32 * 0.05);
                hp = target.get_hp();
                if strikes.len() == 3 {
                    break;
                }
            }
        }
        assert_eq!(strikes.len(), 3);
        assert!(returned_to_hover);
        strikes
    }

    #[test]
    fn repeated_claw_strikes_are_faster_than_thunder_bird_dives() {
        let gargoyle = strike_times(PrefabType::StoneGargoyle);
        let bird = strike_times(PrefabType::ThunderBird);
        let gargoyle_interval = gargoyle[2] - gargoyle[1];
        let bird_interval = bird[2] - bird[1];
        assert!(gargoyle_interval < bird_interval * 0.75);
        println!("gargoyle strikes={gargoyle:?}; thunder_bird strikes={bird:?}");
    }

    #[test]
    fn interrupted_dive_releases_hover_when_target_dies_or_becomes_airborne() {
        for destroyed in [true, false] {
            let context = context();
            let object = spawn(&context, PrefabType::StoneGargoyle);
            let (target_object, target) = target(&context, 0.0);
            let mob = object.get_component::<ThunderBirdMob>().unwrap();
            mob.as_behavior_mob()
                .set_state(mob.attacking_state(target.clone()));
            assert!(!object.get_component::<ZPhysics>().unwrap().can_hover());
            if destroyed {
                target_object.destroy();
            } else {
                target_object.set_position(Vector3::new(6.2, AERIAL_MOB_INIT_HEIGHT, 5.0));
            }
            Component::update(mob.as_ref());
            assert_eq!(target.get_hp(), 10_000);
            assert!(object.get_component::<ZPhysics>().unwrap().can_hover());
        }
    }
}
