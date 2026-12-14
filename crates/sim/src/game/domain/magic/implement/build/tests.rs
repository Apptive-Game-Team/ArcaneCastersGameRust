//! Tests of the `build` summoning magics. Java has no test for these classes; each test pins one
//! rule of the Java source: the bean name, the prefab it declares through
//! `ObjectSummoningMagic.summonedPrefab`, and where the cast puts the body.

use crate::game::config::game_config::DROP_MAGIC_INITIAL_HEIGHT;
use crate::game::domain::magic::magic_registry::MagicRegistry;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component` bean name and the `PrefabType` its constructor passes to `super`.
const SUMMONING_MAGICS: [(&str, PrefabType); 24] = [
    ("cannon", PrefabType::GroundCannon),
    ("fire_slime_nest", PrefabType::FireSummon),
    ("healing_totem", PrefabType::HealingTotem),
    ("lightning_slime_nest", PrefabType::ElectricSummon),
    ("mana_well", PrefabType::ManaWell),
    ("nature_slime_nest", PrefabType::PveNatureSlimeNest),
    ("pve_water_slime_nest", PrefabType::PveWaterSlimeNest),
    ("repair_totem", PrefabType::RepairTotem),
    ("rock_slime_nest", PrefabType::RockSummon),
    ("seed_nest", PrefabType::SeedNest),
    ("titan_remnant", PrefabType::TitanRemnant),
    ("tower", PrefabType::GroundTower),
    ("towerback", PrefabType::Towerback),
    ("bubble_generator", PrefabType::BubbleGenerator),
    ("crater", PrefabType::Crater),
    ("dragon_tower", PrefabType::DragonTower),
    ("electric_tower", PrefabType::ElectricTower),
    ("firework_tower", PrefabType::FireworkTower),
    ("life_tree", PrefabType::LifeTree),
    ("rock_turret", PrefabType::RockTurret),
    ("shock_trap", PrefabType::ShockTrap),
    ("wind_totem", PrefabType::WindTotem),
    ("vine_colony", PrefabType::VineColony),
    ("wind_slime_nest", PrefabType::WindSummon),
];

/// The three magics that override `run` to put the body on the floor.
const GROUNDED: [&str; 3] = ["cannon", "tower", "dragon_tower"];

#[test]
fn every_build_magic_is_registered_and_declares_the_prefab_it_summons() {
    let registry = MagicRegistry::standard();

    for (bean, prefab_type) in SUMMONING_MAGICS {
        let magic = registry
            .get_bean(bean)
            .unwrap_or_else(|| panic!("no magic bean {bean}"));
        let summoning = magic
            .as_object_summoning()
            .unwrap_or_else(|| panic!("{bean} is not an ObjectSummoningMagic"));
        assert_eq!(summoning.summoned_prefab(), prefab_type, "{bean}");
    }
}

#[test]
fn a_cast_summons_the_prefab_for_the_caster_at_the_cast_position() {
    let registry = MagicRegistry::standard();

    for (bean, prefab_type) in SUMMONING_MAGICS {
        let context = GameContext::for_test();
        let magic = registry.get_bean(bean).expect("registered");

        magic.run(&context, Master::RightPlayer, Vector3::new(3.0, 0.0, 4.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 1, "{bean}");
        assert_eq!(spawned[0].get_type(), prefab_type, "{bean}");
        assert_eq!(spawned[0].get_master(), Master::RightPlayer, "{bean}");
        let height = if bean == "rock_turret" {
            DROP_MAGIC_INITIAL_HEIGHT
        } else {
            0.0
        };
        assert_eq!(
            spawned[0].get_position(),
            Vector3::new(3.0, height, 4.0),
            "{bean}"
        );
    }
}

#[test]
fn cannon_tower_and_dragon_tower_land_on_the_floor_whatever_height_the_cast_has() {
    let registry = MagicRegistry::standard();

    for bean in GROUNDED {
        let context = GameContext::for_test();
        let magic = registry.get_bean(bean).expect("registered");

        magic.run(&context, Master::LeftPlayer, Vector3::new(3.0, 2.5, 4.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 1, "{bean}");
        assert_eq!(
            spawned[0].get_position(),
            Vector3::new(3.0, 0.0, 4.0),
            "{bean}"
        );
    }
}

#[test]
fn the_other_summons_keep_the_height_of_the_cast() {
    let registry = MagicRegistry::standard();

    for (bean, _) in SUMMONING_MAGICS {
        if GROUNDED.contains(&bean) || bean == "rock_turret" {
            continue;
        }
        let context = GameContext::for_test();
        let magic = registry.get_bean(bean).expect("registered");

        magic.run(&context, Master::LeftPlayer, Vector3::new(3.0, 2.5, 4.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(
            spawned[0].get_position(),
            Vector3::new(3.0, 2.5, 4.0),
            "{bean}"
        );
    }
}

#[test]
fn rock_turret_drops_to_the_ground_at_the_aim_point() {
    let context = GameContext::for_test();
    let registry = MagicRegistry::standard();
    let magic = registry.get_bean("rock_turret").expect("registered");
    magic.run(&context, Master::LeftPlayer, Vector3::new(8.0, 2.5, 4.0));
    let spawned = context
        .get_game_session_data()
        .game_objects_to_add_snapshot();
    let turret = &spawned[0];

    assert_eq!(
        turret.get_position(),
        Vector3::new(8.0, DROP_MAGIC_INITIAL_HEIGHT, 4.0)
    );
    let physics = turret.get_component::<ZPhysics>().expect("falling turret");
    context.set_delta_time(0.05);
    for _ in 0..60 {
        physics.apply_z_force();
    }

    assert_eq!(turret.get_position(), Vector3::new(8.0, 0.0, 4.0));
}
