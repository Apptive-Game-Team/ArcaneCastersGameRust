//! Ports of the Java tests of the `build` initializers: `DragonTowerPrefabInitializerTest`,
//! `FireworkTowerPrefabInitializerTest`,
//! `RepairTotemPrefabInitializerTest`, `RockTurretPrefabInitializerTest`,
//! `ShockTrapPrefabInitializerTest`, `TitanRemnantPrefabInitializerTest` and the three `build`
//! cases of `TotemEffectRadiusPrefabInitializerTest`.
//!
//! Java mocks `GameObjectParameters`; each test lists the same values as parameter rows. Java
//! reads private fields with `ReflectionTestUtils` where a component has no getter; the port
//! checks the same value through behavior instead (a totem heals only inside its effect radius).

use super::test_support::{Initialized, all_components, component, components_of, initialize};
use super::*;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::Component;
use crate::game::domain::object::component::build::repair_aura::RepairAura;
use crate::game::domain::object::component::effect::receiver::building_effect_receiver::BuildingEffectReceiver;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::magic::firework_launcher::FireworkLauncher;
use crate::game::domain::object::component::magic::flame_launcher::FlameLauncher;
use crate::game::domain::object::component::magic::shock_trap_detector::ShockTrapDetector;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use crate::game::domain::object::component::mob::simple::healing_totem::HealingTotem;
use crate::game::domain::object::component::mob::simple::titan_remnant_mob::TitanRemnantMob;
use crate::game::domain::object::component::mob::simple::tower::Tower;
use crate::game::domain::object::component::physic::collider::Collider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::dto::frame::gauge_category::GaugeCategory;

fn build(
    initializer: &dyn PrefabInitializer,
    position: Vector3,
    rows: &[(&str, &str, f64)],
) -> Initialized {
    initialize(initializer, Master::LeftPlayer, position, rows)
}

fn circle_radius(game_object: &GameObject) -> (f32, bool) {
    let collider = game_object
        .get_first_circle_collider()
        .expect("a circle collider");
    let circle = collider.as_circle().expect("a circle");
    (circle.get_radius(), circle.is_trigger())
}

fn time_to_live_gauge(game_object: &GameObject) -> crate::game::dto::frame::gauge_dto::GaugeDto {
    component::<TimedSelfDestroyer>(game_object)
        .expect("a TimedSelfDestroyer")
        .get_gauge()
}

#[test]
fn every_build_initializer_is_registered_under_its_bean_name() {
    let provider = PrefabProvider::standard();
    for prefab_type in [
        PrefabType::BubbleGenerator,
        PrefabType::Crater,
        PrefabType::DragonTower,
        PrefabType::ElectricTower,
        PrefabType::FireworkTower,
        PrefabType::LifeTree,
        PrefabType::RepairTotem,
        PrefabType::RockTurret,
        PrefabType::ShockTrap,
        PrefabType::TitanRemnant,
        PrefabType::WindTotem,
    ] {
        let initializer = provider
            .get(prefab_type)
            .unwrap_or_else(|| panic!("no initializer for {prefab_type:?}"));
        assert_eq!(initializer.prefab_type(), prefab_type);
    }
}

mod dragon_tower {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::dragon_tower_prefab_initializer::DragonTowerPrefabInitializer;

    const ROWS: &[(&str, &str, f64)] = &[
        ("dragon_tower", "mass", 1.0),
        ("dragon_tower", "radius", 0.8),
        ("dragon_tower", "hp", 120.0),
        ("dragon_tower", "attack_interval", 1.5),
        ("dragon_tower", "attack_range", 8.0),
        ("dragon_tower", "duration", 20.0),
    ];

    #[test]
    fn advertises_dragon_tower_prefab_type() {
        assert_eq!(
            DragonTowerPrefabInitializer.prefab_type(),
            PrefabType::DragonTower
        );
    }

    #[test]
    fn builds_a_launcher_tower_that_expires_after_duration() {
        let built = build(&DragonTowerPrefabInitializer, Vector3::ZERO, ROWS);
        let tower = &built.game_object;

        assert!(tower.get_element().has(ElementType::Fire));
        let body = tower.first_body_collider().expect("body collider");
        let cylinder = body.as_cylinder().expect("cylinder");
        assert_eq!(cylinder.get_radius(), 0.8);
        assert_eq!(cylinder.get_height(), 3.0);
        assert!(!body.is_trigger());
        let mob = component::<DummyMob>(tower).expect("a DummyMob");
        assert_eq!(mob.get_hp(), 120);
        assert_eq!(mob.get_max_hp(), 120);
        assert!(component::<FlameLauncher>(tower).is_some());
        assert_eq!(time_to_live_gauge(tower).max_value, 20.0);
        assert!(component::<CommonEffectReceiver>(tower).is_some());
    }

    // dragon_tower does not pick a target, so it must not carry the detector-driven Tower
    // component that every other tower uses.
    #[test]
    fn does_not_attach_the_targeting_tower_component() {
        let built = build(&DragonTowerPrefabInitializer, Vector3::ZERO, ROWS);

        assert!(component::<Tower>(&built.game_object).is_none());
    }
}

mod titan_remnant {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::titan_remnant_prefab_initializer::TitanRemnantPrefabInitializer;

    #[test]
    fn configures_durable_timed_rock_building() {
        let built = build(
            &TitanRemnantPrefabInitializer,
            Vector3::ZERO,
            &[
                ("titan_remnant", "mass", 8.0),
                ("titan_remnant", "radius", 1.2),
                ("titan_remnant", "hp", 40.0),
                ("titan_remnant", "attack_interval", 2.0),
                ("titan_remnant", "attack_range", 5.0),
                ("titan_remnant", "duration", 15.0),
            ],
        );
        let remnant = &built.game_object;

        assert!(remnant.get_element().native_has(ElementType::Rock));
        assert_eq!(circle_radius(remnant).0, 1.2);
        assert!(component::<RigidBody>(remnant).is_some());
        assert!(component::<TitanRemnantMob>(remnant).is_some());
        assert!(component::<BuildingEffectReceiver>(remnant).is_some());
        assert!(component::<RockDeathRemnant>(remnant).is_some());
        let gauge = time_to_live_gauge(remnant);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
        assert_eq!(gauge.max_value, 15.0);
    }
}

mod firework_tower {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::firework_tower_prefab_initializer::FireworkTowerPrefabInitializer;
    use test_support::prefab_types_spawned;

    const ROWS: &[(&str, &str, f64)] = &[
        ("firework_tower", "mass", -1.0),
        ("firework_tower", "radius", 1.2),
        ("firework_tower", "hp", 500.0),
        ("firework_tower", "attack_interval", 4.0),
        ("firework_tower", "attack_offset", 3.0),
        ("firework_tower", "duration", 60.0),
    ];

    #[test]
    fn advertises_firework_tower_prefab_type() {
        assert_eq!(
            FireworkTowerPrefabInitializer.prefab_type(),
            PrefabType::FireworkTower
        );
    }

    #[test]
    fn wires_hp_collider_and_duration_from_parameters() {
        let built = build(&FireworkTowerPrefabInitializer, Vector3::ZERO, ROWS);
        let tower = &built.game_object;

        assert_eq!(circle_radius(tower), (1.2, false));
        // `getComponents().add` for these two, `addComponent` for the rest.
        assert!(tower.get_components::<RigidBody>().len() == 1);
        assert!(tower.get_components::<BuildingEffectReceiver>().len() == 1);
        let mob = tower.get_components_to_add_of::<DummyMob>();
        assert_eq!(mob[0].get_hp(), 500);
        assert_eq!(mob[0].get_max_hp(), 500);
        let destroyers = tower.get_components_to_add_of::<TimedSelfDestroyer>();
        assert_eq!(destroyers[0].get_gauge().max_value, 60.0);
        assert!(tower.get_element().has(ElementType::Fire));
    }

    #[test]
    fn firework_launcher_uses_attack_interval_and_attack_offset_from_parameters() {
        let built = build(
            &FireworkTowerPrefabInitializer,
            Vector3::new(5.0, 0.0, 5.0),
            ROWS,
        );
        let launcher = built
            .game_object
            .get_components_to_add_of::<FireworkLauncher>()[0]
            .clone();

        // attack_offset (3) / FireworkLauncher's horizontal speed (6) = 0.5s of flight after the
        // launch tick before the shell appears at the impact point.
        built.context.set_delta_time(4.0);
        launcher.update(); // launch tick: shot is in flight, no shell yet
        assert!(!prefab_types_spawned(&built.context).contains(&PrefabType::FireworkShell));

        built.context.set_delta_time(0.5);
        launcher.update(); // flight duration elapses: the shell lands at the impact point

        let spawned = built
            .context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        let shells: Vec<_> = spawned
            .iter()
            .filter(|spawned| spawned.get_type() == PrefabType::FireworkShell)
            .collect();
        assert_eq!(shells.len(), 1);
        // attack_offset = 3, tower faces +X as the left player, so impact is at x = 5 + 3 = 8.
        assert_eq!(shells[0].get_position(), Vector3::new(8.0, 0.0, 5.0));
    }
}

mod repair_totem {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::repair_totem_prefab_initializer::RepairTotemPrefabInitializer;

    #[test]
    fn wires_hp_radius_and_duration_from_parameters_onto_their_components() {
        // RADIUS (body collider) and EFFECT_RADIUS (repair aura range) differ so a read of the
        // wrong one fails instead of passing by coincidence.
        let built = build(
            &RepairTotemPrefabInitializer,
            Vector3::ZERO,
            &[
                ("repair_totem", "hp", 150.0),
                ("repair_totem", "radius", 4.0),
                ("repair_totem", "effect_radius", 6.0),
                ("repair_totem", "duration", 20.0),
                ("repair_totem", "mass", 1_000_000.0),
            ],
        );
        let totem = &built.game_object;

        assert_eq!(
            component::<DummyMob>(totem).unwrap().get_gauge().max_value,
            150.0
        );
        assert_eq!(circle_radius(totem).0, 4.0);
        assert!(component::<RepairAura>(totem).is_some());
        assert_eq!(time_to_live_gauge(totem).max_value, 20.0);
        assert!(component::<BuildingEffectReceiver>(totem).is_some());
        assert!(totem.element_total().contains(&ElementType::Nature));
    }
}

mod rock_turret {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::rock_turret_prefab_initializer::RockTurretPrefabInitializer;

    #[test]
    fn uses_configured_rock_turret_duration_for_lifetime() {
        let built = build(
            &RockTurretPrefabInitializer,
            Vector3::ZERO,
            &[
                ("rock_turret", "mass", 99999.0),
                ("rock_turret", "radius", 0.5),
                ("rock_turret", "hp", 40.0),
                ("rock_turret", "damage", 2.0),
                ("rock_turret", "attack_interval", 0.5),
                ("rock_turret", "attack_range", 3.0),
                ("rock_turret", "duration", 7.0),
            ],
        );

        let gauge = time_to_live_gauge(&built.game_object);

        assert_eq!(gauge.max_value, 7.0);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
    }
}

mod shock_trap {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::shock_trap_prefab_initializer::ShockTrapPrefabInitializer;

    // RADIUS (body collider) and EFFECT_RADIUS (detection range) differ so a read of the wrong one
    // fails instead of passing by coincidence. Regression test for issue #562: the collider and
    // the detector used to both receive RADIUS.
    fn shock_trap() -> Initialized {
        build(
            &ShockTrapPrefabInitializer,
            Vector3::ZERO,
            &[
                ("shock_trap", "mass", 5.0),
                ("shock_trap", "radius", 2.5),
                ("shock_trap", "effect_radius", 3.5),
                ("shock_trap", "hp", 30.0),
                ("shock_trap", "trigger_delay", 1.2),
                ("shock_trap", "stun_duration", 2.4),
            ],
        )
    }

    #[test]
    fn wires_shock_trap_components_from_parameters() {
        let built = shock_trap();
        let trap = &built.game_object;

        assert!(trap.get_element().native_has(ElementType::Lightning));
        assert!(component::<RigidBody>(trap).is_some());
        assert!(component::<DummyMob>(trap).is_some());
        assert!(component::<BuildingEffectReceiver>(trap).is_some());
        assert!(component::<ShockTrapDetector>(trap).is_some());
        assert!(component::<TimedSelfDestroyer>(trap).is_none());
    }

    #[test]
    fn gives_the_collider_the_body_radius() {
        assert_eq!(circle_radius(&shock_trap().game_object).0, 2.5);
    }
}

// V084 redefined `range` on these objects as the cast range (6) and moved their area to
// `effect_radius` (1.5). Both are set to different values so an initializer that reads the cast
// range fails here. Java reads the totem's private `healRange`; the port heals one ally inside
// the effect radius and one outside it, but inside the cast range.
mod totem_effect_radius {
    use super::*;
    use crate::game::domain::object::prefab::implement::build::life_tree_prefab_initializer::LifeTreePrefabInitializer;

    use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;

    #[test]
    fn heals_the_lowest_health_fraction_once_per_second_until_empty() {
        let built = tree();
        built.context.set_delta_time(1.0);
        let totem = components_of::<HealingTotem>(&built.game_object)[0].clone();
        let (_, other) = ally(&built, Vector3::ZERO);
        let (target, unit) = ally(&built, Vector3::ZERO);
        unit.mob_base().set_max_hp(1000);
        unit.mob_base().set_hp(20);
        for (hp, charge_left) in [
            (120, 130.0),
            (220, 80.0),
            (320, 30.0),
            (400, 0.0),
            (450, 0.0),
        ] {
            totem.update();
            assert_eq!(unit.get_hp(), hp);
            assert_eq!(other.get_hp(), 10);
            assert_eq!(charge(&built), charge_left);
            assert_heal_effect(&built, "LifeTreeHeal", &target);
        }
    }

    fn assert_heal_effect(built: &Initialized, kind: &str, target: &GameObject) {
        use crate::game::dto::frame::projectile::{
            projectile_dto::ProjectileDto, projectile_target::ProjectileTarget,
        };
        let events = built.context.drain_events::<ProjectileDto>();
        assert_eq!(events.len(), 1);
        let heal = &events[0];
        assert_eq!(heal.r#type, kind);
        assert_eq!(heal.duration, 1.0);
        assert!(
            matches!(&heal.start, ProjectileTarget::Reference(r) if r.id == built.game_object.get_id())
        );
        assert!(matches!(&heal.end, ProjectileTarget::Reference(r) if r.id == target.get_id()));
    }

    #[test]
    fn healing_totem_saves_charge_until_carried_and_only_heals_its_carrier() {
        use crate::game::domain::object::component::test_support::FixedPhysics;
        use crate::game::domain::object::prefab::implement::misc::healing_totem_prefab_initializer::HealingTotemPrefabInitializer;
        let built = build(
            &HealingTotemPrefabInitializer,
            Vector3::ZERO,
            &[
                ("healing_totem", "mass", 1.0),
                ("healing_totem", "hp", 100.0),
                ("healing_totem", "damage", -100.0),
                ("healing_totem", "radius", 0.5),
                ("healing_totem", "effect_radius", 1.5),
                ("healing_totem", "attack_interval", 1.0),
                ("healing_totem", "duration", 60.0),
                ("healing_totem", "battery_capacity", 800.0),
                ("healing_totem", "battery_initial_percent", 25.0),
                ("healing_totem", "battery_charge_per_second", 40.0),
            ],
        );
        let physics = Rc::new(FixedPhysics::default());
        built.context.set_physics(physics.clone());
        built.context.set_delta_time(1.0);
        let (carrier, unit) = ally(&built, Vector3::ZERO);
        let (other, wounded) = ally(&built, Vector3::ZERO);
        wounded.mob_base().set_hp(1);
        built.game_object.update();
        assert_eq!(charge(&built), 240.0);
        let totem = components_of::<HealingTotem>(&built.game_object)[0].clone();
        totem.apply_damage(AttackInfo::new(5, ElementType::None));
        assert_eq!(totem.get_hp(), 95);
        let second = built.context.get_tick_rate();
        built.context.set_frame_num(second);
        physics.objects.replace(vec![carrier.clone(), other]);
        built.game_object.update();
        assert_eq!(unit.get_hp(), 20);
        assert_eq!(wounded.get_hp(), 1);
        assert_eq!(charge(&built), 270.0);
        totem.apply_damage(AttackInfo::new(5, ElementType::None));
        assert_eq!(totem.get_hp(), 95);
        assert_heal_effect(&built, "HealingTotemHeal", &carrier);
        assert_eq!(
            crate::game::util::snapshot_mapper::to_dto(&built.game_object).carrier_id,
            Some(carrier.get_id())
        );
        assert_eq!(
            crate::game::dto::updated_object_dto::UpdatedObjectDto::from_game_object(
                &built.game_object
            )
            .carrier_id,
            Some(carrier.get_id())
        );
        built.game_object.update();
        assert_eq!(charge(&built), 310.0);
        assert_eq!(wounded.get_hp(), 1);
        carrier.set_status(crate::game::dto::Status::Attack);
        built.context.set_frame_num(2 * second - 1);
        built.game_object.update();
        assert_eq!(charge(&built), 310.0);
        unit.apply_damage(AttackInfo::new(5, ElementType::None));
        assert_eq!(unit.get_hp(), 15);
        built.context.set_frame_num(2 * second);
        built.game_object.update();
        assert_eq!(unit.get_hp(), 20);
        assert_eq!(charge(&built), 305.0);
        built.context.set_frame_num(3 * second - 1);
        built.game_object.update();
        assert_eq!(charge(&built), 345.0);
        carrier.destroy();
        totem.apply_damage(AttackInfo::new(5, ElementType::None));
        assert_eq!(totem.get_hp(), 90);
        built.game_object.update();
        assert_eq!(wounded.get_hp(), 20);
    }

    #[test]
    fn charge_rate_is_independent_of_heal_interval() {
        let built = build(
            &LifeTreePrefabInitializer,
            Vector3::ZERO,
            &[
                ("life_tree", "mass", 1.0),
                ("life_tree", "hp", 100.0),
                ("life_tree", "damage", -100.0),
                ("life_tree", "radius", 0.5),
                ("life_tree", "effect_radius", 1.5),
                ("life_tree", "duration", 60.0),
                ("life_tree", "attack_interval", 0.5),
                ("life_tree", "battery_capacity", 600.0),
                ("life_tree", "battery_initial_percent", 0.0),
                ("life_tree", "battery_charge_per_second", 4.0),
            ],
        );
        let (_, unit) = ally(&built, Vector3::ZERO);
        built.context.set_delta_time(2.5);
        built.game_object.update();
        assert_eq!(unit.get_hp(), 18);
        assert_eq!(charge(&built), 0.0);
    }

    fn tree() -> Initialized {
        build(
            &LifeTreePrefabInitializer,
            Vector3::ZERO,
            &[
                ("life_tree", "mass", 1.0),
                ("life_tree", "hp", 100.0),
                ("life_tree", "damage", -100.0),
                ("life_tree", "radius", 0.5),
                ("life_tree", "range", 6.0),
                ("life_tree", "effect_radius", 1.5),
                ("life_tree", "attack_interval", 1.0),
                ("life_tree", "duration", 60.0),
            ],
        )
    }

    fn charge(built: &Initialized) -> f32 {
        let gauges = crate::game::util::gauge_extractor::extract_gauge_dto(&built.game_object);
        assert!(gauges.iter().any(|g| g.category == GaugeCategory::Hp));
        assert!(gauges.iter().any(|g| g.category == GaugeCategory::Ttl));
        let battery = gauges
            .iter()
            .find(|g| g.category == GaugeCategory::Battery)
            .unwrap();
        assert_eq!(
            battery.max_value,
            if built
                .game_object
                .has_component::<crate::game::domain::object::component::item::Item>()
            {
                800.0
            } else {
                600.0
            }
        );
        battery.value
    }

    #[test]
    fn battery_stores_unused_healing_and_charges_only_for_missing_hp() {
        let built = tree();
        let totem = components_of::<HealingTotem>(&built.game_object)[0].clone();
        assert_eq!(charge(&built), 180.0);
        built.context.set_delta_time(0.5);
        totem.update();
        assert_eq!(charge(&built), 180.0);
        let (_, unit) = ally(&built, Vector3::ZERO);
        unit.mob_base().set_hp(19);
        totem.update();
        assert_eq!(unit.get_hp(), 20);
        assert_eq!(charge(&built), 229.0);
        built.context.set_delta_time(10.0);
        totem.update();
        assert_eq!(charge(&built), 600.0);
    }

    #[test]
    fn life_tree_starts_cooldown_only_after_restoring_hp() {
        let built = tree();
        let tree = components_of::<HealingTotem>(&built.game_object)[0].clone();
        let tick = |dt| {
            built.context.set_delta_time(dt);
            tree.update();
        };
        tick(2.0);
        let (target, unit) = ally(&built, Vector3::ZERO);
        unit.mob_base().set_hp(20);
        tick(0.2);
        unit.mob_base().set_hp(19);
        tick(0.1);
        assert_eq!(unit.get_hp(), 20);
        assert_heal_effect(&built, "LifeTreeHeal", &target);
        unit.mob_base().set_hp(10);
        tick(0.99);
        assert_eq!(unit.get_hp(), 10);
        tick(0.01);
        assert_eq!(unit.get_hp(), 20);
        assert_heal_effect(&built, "LifeTreeHeal", &target);
    }

    #[test]
    fn life_tree_can_heal_on_its_first_frame() {
        let built = tree();
        let (_, unit) = ally(&built, Vector3::ZERO);
        built.context.set_delta_time(0.02);
        built.game_object.update();
        assert_eq!(unit.get_hp(), 20);
        assert_eq!(charge(&built), 170.0);
    }

    #[test]
    fn life_tree_heals_within_effect_radius() {
        let built = tree();
        built.context.set_delta_time(1.0);
        let near = ally(&built, Vector3::new(1.0, 0.0, 0.0));
        let far = ally(&built, Vector3::new(3.0, 0.0, 0.0));
        let totem = components_of::<HealingTotem>(&built.game_object)[0].clone();

        totem.update();

        assert_eq!(near.1.get_hp(), 20);
        assert_eq!(far.1.get_hp(), 10);
    }

    /// An injured ally of the totem's master: hp 10 of 20.
    fn ally(built: &Initialized, position: Vector3) -> (GameObjectRefHolder, Rc<Slime>) {
        let object = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::ZapMouse,
            position,
            &built.context,
        );
        object.set_status(crate::game::dto::Status::Idle);
        built
            .context
            .get_game_session_data()
            .push_game_object(object.clone());
        let mob = Slime::new(&object, 20, 1.0, 1, 10, 1.0);
        object.add_component_immediately(mob.clone());
        mob.apply_damage(AttackInfo::new(10, ElementType::None));
        (object, mob)
    }

    type GameObjectRefHolder = crate::game::domain::object::game_object::GameObjectRef;
    use std::rc::Rc;
}

#[test]
fn crater_carries_the_five_components_the_java_initializer_adds() {
    use crate::game::domain::object::prefab::implement::build::crater_prefab_initializer::CraterPrefabInitializer;
    let built = build(
        &CraterPrefabInitializer,
        Vector3::ZERO,
        &[
            ("crater", "mass", 1.0),
            ("crater", "radius", 1.0),
            ("crater", "hp", 10.0),
            ("crater", "attack_interval", 1.0),
            ("crater", "duration", 5.0),
        ],
    );

    assert_eq!(all_components(&built.game_object).len(), 5);
    assert!(
        built
            .game_object
            .get_element()
            .native_has(ElementType::Fire)
    );
}

#[test]
fn wind_totem_lives_for_hp_times_attack_interval_over_damage_seconds_truncated_to_an_int() {
    use crate::game::domain::object::prefab::implement::build::wind_totem_prefab_initializer::WindTotemPrefabInitializer;
    let built = build(
        &WindTotemPrefabInitializer,
        Vector3::ZERO,
        &[
            ("wind_totem", "mass", 1.0),
            ("wind_totem", "radius", 0.5),
            ("wind_totem", "hp", 100.0),
            ("wind_totem", "attack_interval", 1.5),
            ("wind_totem", "damage", 4.0),
            ("wind_totem", "push_force", 3.0),
            ("wind_totem", "push_range_x", 2.0),
            ("wind_totem", "push_range_y", 1.0),
            ("wind_totem", "push_range_z", 2.0),
        ],
    );

    // (int) (100 * 1.5 / 4) = 37
    assert_eq!(time_to_live_gauge(&built.game_object).max_value, 37.0);
    assert!(
        built
            .game_object
            .get_element()
            .native_has(ElementType::Wind)
    );
}
