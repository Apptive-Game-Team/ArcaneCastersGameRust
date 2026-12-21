//! Ports of `PveDimensionToadPrefabInitializerTest`, `PveEvilEntPrefabInitializerTest` (the
//! cases that need no card initializer or scenario installer), `SimplePveBossInitializerTest`, and
//! tests of the magic lookup that the Java class gets from Spring.
//!
//! Java mocks `Parameters`; each test lists the same values as parameter rows. Java gives the
//! mocked context a delta time of 0.05; the port sets it on a real test context.

use std::rc::Rc;

use super::super::build::test_support::{
    Initialized, component, components_of, context_with, initialize, prefab_types_spawned,
};
use super::pve_brick_golem_prefab_initializer::PveBrickGolemPrefabInitializer;
use super::pve_corrupted_vine_spirit_prefab_initializer::PveCorruptedVineSpiritPrefabInitializer;
use super::pve_corrupted_wind_spirit_prefab_initializer::PveCorruptedWindSpiritPrefabInitializer;
use super::pve_dimension_toad_prefab_initializer::PveDimensionToadPrefabInitializer;
use super::pve_evil_ent_prefab_initializer::PveEvilEntPrefabInitializer;
use super::pve_fire_tadpole_prefab_initializer::PveFireTadpolePrefabInitializer;
use super::pve_lightning_tadpole_prefab_initializer::PveLightningTadpolePrefabInitializer;
use super::simple_pve_boss_initializer::{BossMagicParser, BossMagicParserService};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::Component;
use crate::game::domain::object::component::magic::spawner::Spawner;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::statemachine::attacker::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::{
    BossMagic, PVEBossMob,
};
use crate::game::domain::object::component::mob::statemachine::attacker::pve_evil_ent_mob::PveEvilEntMob;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_gate_keeper_mob::PveGateKeeperMob;
use crate::game::domain::object::component::mob::statemachine::attacker::vine_witch_mob::{
    VineFan, VineWitchMob,
};
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::pve::pve_objective_target;
use crate::game::dto::Master;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::service::game_context::GameContext;

const TICK_SEC: f32 = 0.05;

/// One update of every live component of the object, `frames` times, as the Java tests do.
fn tick(game_object: &GameObjectRef, frames: usize) {
    for _ in 0..frames {
        for component in game_object.get_all_components() {
            component.update();
        }
    }
}

fn started(built: &Initialized) -> GameObjectRef {
    built.game_object.flush_components();
    built.game_object.clone()
}

#[test]
fn every_pve_initializer_is_registered_under_its_bean_name() {
    let provider = PrefabProvider::standard();
    for (prefab_type, bean_name) in [
        (PrefabType::PveBrickGolem, "pve_brick_golem_prefab"),
        (
            PrefabType::PveCorruptedVineSpirit,
            "pve_corrupted_vine_spirit_prefab",
        ),
        (
            PrefabType::PveCorruptedWindSpirit,
            "pve_corrupted_wind_spirit_prefab",
        ),
        (PrefabType::PveDimensionToad, "pve_dimension_toad_prefab"),
        (PrefabType::PveEvilEnt, "pve_evil_ent_prefab"),
        (PrefabType::PveFireTadpole, "pve_fire_tadpole_prefab"),
        (
            PrefabType::PveLightningTadpole,
            "pve_lightning_tadpole_prefab",
        ),
        (
            PrefabType::PveNatureSlimeNest,
            "pve_nature_slime_nest_prefab",
        ),
        (PrefabType::PveVineColony, "pve_vine_colony_prefab"),
        (PrefabType::PveVineWitch, "pve_vine_witch_prefab"),
        (PrefabType::PveWaterSlimeNest, "pve_water_slime_nest_prefab"),
    ] {
        assert_eq!(prefab_type.get_bean_name(), bean_name);
        let initializer = provider
            .get(prefab_type)
            .unwrap_or_else(|| panic!("no initializer for {bean_name}"));
        assert_eq!(initializer.prefab_type(), prefab_type);
    }
}

mod dimension_toad {
    use super::*;

    const SPAWN_INTERVAL_SEC: f32 = 10.0;

    fn rows() -> Vec<(&'static str, &'static str, f64)> {
        let mut rows = vec![
            ("pve_dimension_toad", "hp", 800.0),
            ("pve_dimension_toad", "mass", 1000.0),
            ("pve_dimension_toad", "radius", 0.65),
            ("pve_dimension_toad", "spawn_interval", 10.0),
        ];
        for (tadpole, damage, speed) in [
            ("pve_fire_tadpole", 12.0, 0.9),
            ("pve_lightning_tadpole", 10.0, 1.0),
        ] {
            rows.extend([
                (tadpole, "hp", 30.0),
                (tadpole, "damage", damage),
                (tadpole, "mass", 1.0),
                (tadpole, "speed", speed),
                (tadpole, "attack_interval", 1.0),
                (tadpole, "radius", 0.3),
                (tadpole, "duration", 20.0),
            ]);
        }
        rows
    }

    fn new_toad() -> Initialized {
        let built = initialize(
            &PveDimensionToadPrefabInitializer,
            Master::RightPlayer,
            Vector3::new(14.0, 0.0, 5.0),
            &rows(),
        );
        built.context.set_delta_time(TICK_SEC);
        started(&built);
        built
    }

    fn spawned_tadpoles(context: &GameContext) -> Vec<PrefabType> {
        prefab_types_spawned(context)
            .into_iter()
            .filter(|prefab_type| {
                matches!(
                    prefab_type,
                    PrefabType::PveFireTadpole | PrefabType::PveLightningTadpole
                )
            })
            .collect()
    }

    #[test]
    fn stays_put_and_never_attacks_even_with_a_threat_next_to_it() {
        let built = new_toad();
        let toad = &built.game_object;
        crate::game::domain::object::game_object::GameObject::new(
            Master::LeftPlayer,
            PrefabType::LeafSlime,
            Vector3::new(13.0, 0.0, 5.0),
            &built.context,
        );
        let before = toad.get_position();

        tick(toad, 20 * 30);

        assert_eq!(toad.get_position().get_x(), before.get_x());
        assert_eq!(toad.get_position().get_z(), before.get_z());
        let mob = toad.get_component::<dyn Mob>().expect("a mob");
        assert!(
            toad.get_component::<PveGateKeeperMob>().is_some(),
            "the first Mob must be the gate keeper"
        );
        assert_eq!(mob.get_speed().borrow().total(), 0.0);
        assert!(toad.get_components::<MeleeAttackMob>().is_empty());
        assert!(!toad.get_components::<dyn Collidable>().is_empty());
        assert!(toad.get_element().native_has(ElementType::Fire));
        assert!(toad.get_element().native_has(ElementType::Lightning));
    }

    #[test]
    fn spawns_fire_and_lightning_tadpoles_in_turn_at_the_parameter_interval() {
        let built = new_toad();
        let toad = &built.game_object;
        let frames_per_interval = (SPAWN_INTERVAL_SEC / TICK_SEC) as usize;

        // spawn on summon: the first tick spawns, then one full interval per spawn
        tick(toad, 1);
        assert_eq!(
            spawned_tadpoles(&built.context),
            [PrefabType::PveFireTadpole]
        );
        tick(toad, frames_per_interval - 2);
        assert_eq!(spawned_tadpoles(&built.context).len(), 1);
        tick(toad, 2);
        assert_eq!(
            spawned_tadpoles(&built.context),
            [PrefabType::PveFireTadpole, PrefabType::PveLightningTadpole]
        );
        tick(toad, frames_per_interval);
        assert_eq!(
            spawned_tadpoles(&built.context),
            [
                PrefabType::PveFireTadpole,
                PrefabType::PveLightningTadpole,
                PrefabType::PveFireTadpole
            ]
        );
    }

    #[test]
    fn max_hp_override_from_the_installer_reaches_the_gate_keeper_mob() {
        let built = new_toad();
        let mob = built
            .game_object
            .get_component::<PveGateKeeperMob>()
            .expect("the gate keeper mob");
        assert_eq!(mob.get_max_hp(), 800);

        mob.override_max_hp(200);

        assert_eq!(mob.get_max_hp(), 200);
        assert_eq!(mob.get_hp(), 200);
    }

    #[test]
    fn killed_toad_is_terminal_and_leaves_no_death_field() {
        let built = new_toad();
        let toad = &built.game_object;
        let mob = toad.get_component::<dyn Mob>().expect("a mob");
        assert!(!pve_objective_target::is_terminal(Some(toad)));

        mob.apply_damage(AttackInfo::new(5000, ElementType::None));

        assert!(toad.is_destroyed());
        assert!(pve_objective_target::is_terminal(Some(toad)));
        let spawned = prefab_types_spawned(&built.context);
        assert!(!spawned.iter().any(|prefab_type| matches!(
            prefab_type,
            PrefabType::FireField
                | PrefabType::ElectricField
                | PrefabType::WaterField
                | PrefabType::LeafField
        )));
    }

    #[test]
    fn tadpoles_expire_after_their_own_duration() {
        let initializers: [&dyn PrefabInitializer; 2] = [
            &PveFireTadpolePrefabInitializer,
            &PveLightningTadpolePrefabInitializer,
        ];
        for initializer in initializers {
            let built = initialize(initializer, Master::RightPlayer, Vector3::ZERO, &rows());
            built.context.set_delta_time(TICK_SEC);
            let tadpole = started(&built);

            assert!(tadpole.get_component::<MeleeAttackMob>().is_some());
            let lifetime = tadpole
                .get_component::<TimedSelfDestroyer>()
                .expect("a lifetime");
            lifetime.update();
            assert!(!tadpole.is_destroyed());
            for _ in 0..(20 * 20) {
                lifetime.update();
            }
            assert!(tadpole.is_destroyed(), "{:?}", initializer.prefab_type());
        }
    }
}

mod evil_ent {
    use super::*;

    fn rows() -> Vec<(&'static str, &'static str, f64)> {
        vec![
            ("pve_evil_ent", "hp", 3000.0),
            ("pve_evil_ent", "mass", 10.0),
            ("pve_evil_ent", "radius", 1.2),
            ("pve_evil_ent", "damage", 9.0),
            ("pve_evil_ent", "attack_interval", 1.8),
            ("pve_evil_ent", "attack_range", 20.0),
            ("pve_evil_ent", "projectile_speed", 14.0),
            ("pve_evil_ent", "sub_damage", 28.0),
            ("pve_evil_ent", "sub_attack_range", 20.0),
            ("pve_evil_ent", "sub_attack_interval", 12.0),
            ("pve_evil_ent", "pull_mass_limit", 5.0),
        ]
    }

    fn new_boss() -> Initialized {
        let built = initialize(
            &PveEvilEntPrefabInitializer,
            Master::RightPlayer,
            Vector3::new(14.0, 0.0, 5.0),
            &rows(),
        );
        built.context.set_delta_time(TICK_SEC);
        built.game_object.set_status(crate::game::dto::Status::Idle);
        started(&built);
        built
            .context
            .get_game_session_data()
            .push_game_object(built.game_object.clone());
        built
    }

    #[test]
    fn registers_under_its_own_names() {
        assert_eq!(
            PrefabType::PveEvilEnt.get_bean_name(),
            "pve_evil_ent_prefab"
        );
        assert_eq!(GameObjectKey::PveEvilEnt.db_name(), "pve_evil_ent");
    }

    #[test]
    fn is_stationary_and_is_the_health_mob_the_installer_finds() {
        let built = new_boss();
        let boss = &built.game_object;
        let before = boss.get_position();

        tick(boss, 20 * 30);

        assert_eq!(boss.get_position().get_x(), before.get_x());
        assert_eq!(boss.get_position().get_z(), before.get_z());
        assert!(boss.get_component::<PveEvilEntMob>().is_some());
        let mob = boss.get_component::<dyn Mob>().expect("a mob");
        assert_eq!(mob.get_speed().borrow().total(), 0.0);
        assert_eq!(mob.get_max_hp(), 3000);
        assert!(!boss.get_components::<dyn Collidable>().is_empty());
        assert!(boss.get_element().native_has(ElementType::Nature));
        assert!(boss.get_element().native_has(ElementType::Fire));
    }

    #[test]
    fn max_hp_override_applies() {
        let built = new_boss();
        let mob = built.game_object.get_component::<dyn Mob>().expect("a mob");

        mob.override_max_hp(400);

        assert_eq!(mob.get_max_hp(), 400);
        assert_eq!(mob.get_hp(), 400);
    }

    #[test]
    fn destroyed_boss_is_terminal_and_leaves_no_death_field() {
        let built = new_boss();
        let boss = &built.game_object;
        assert!(!pve_objective_target::is_terminal(Some(boss)));

        boss.get_component::<dyn Mob>()
            .expect("a mob")
            .apply_damage(AttackInfo::new(5000, ElementType::None));

        assert!(boss.is_destroyed());
        assert!(pve_objective_target::is_terminal(Some(boss)));
        assert!(
            !prefab_types_spawned(&built.context)
                .iter()
                .any(|prefab_type| matches!(
                    prefab_type,
                    PrefabType::FireField | PrefabType::LeafField
                ))
        );
    }

    #[test]
    fn hp_percent_trigger_reads_the_boss_hp() {
        let built = new_boss();
        let mob = built.game_object.get_component::<dyn Mob>().expect("a mob");

        mob.apply_damage(AttackInfo::new(1500, ElementType::None));

        assert_eq!(mob.get_hp(), 1500);
        assert_eq!(mob.get_hp() as f32 / mob.get_max_hp() as f32, 0.5);
    }
}

mod simple_pve_boss {
    use super::*;
    use crate::game::domain::object::prefab::implement::pve::pve_nature_slime_nest_prefab_initializer as nature_slime_nest;
    use crate::game::domain::object::prefab::implement::pve::pve_vine_colony_prefab_initializer as vine_colony;
    use crate::game::domain::object::prefab::implement::pve::pve_vine_witch_prefab_initializer as vine_witch;
    use crate::game::domain::object::prefab::implement::pve::pve_water_slime_nest_prefab_initializer as water_slime_nest;
    use std::cell::RefCell;

    const NEST_ROWS: &[(&str, &str, f64)] = &[
        ("pve_nature_slime_nest", "mass", 1_000_000.0),
        ("pve_nature_slime_nest", "radius", 1.0),
        ("pve_nature_slime_nest", "hp", 1000.0),
    ];

    // Damage finds its target with getComponent(Mob.class). A boss also carries a Spawner, which
    // is a Mob that ignores damage, so the boss mob must be the first Mob or the boss is immortal.
    #[test]
    fn damage_reaches_the_boss_mob_not_the_spawner() {
        let built = initialize(
            &nature_slime_nest::new(),
            Master::RightPlayer,
            Vector3::ZERO,
            NEST_ROWS,
        );
        let nest = started(&built);

        assert!(nest.get_component::<Spawner>().is_some());
        // PhysicSystem only pairs objects that carry a Collidable; projectiles miss a boss
        // without one.
        assert!(!nest.get_components::<dyn Collidable>().is_empty());
        let target = nest.get_component::<dyn Mob>().expect("a mob");
        assert_eq!(target.get_max_hp(), 1000);
        assert!(nest.get_component::<PVEBossMob>().is_some());

        target.apply_damage(AttackInfo::new(100, ElementType::None));
        assert_eq!(nest.get_component::<PVEBossMob>().unwrap().get_hp(), 900);

        // The client's hp bar is the HP gauge; the Spawner's 0/0 must not replace the boss's.
        let mut hp_gauges = crate::game::util::gauge_extractor::extract_gauge_dto(&nest);
        hp_gauges.retain(|gauge| gauge.category == GaugeCategory::Hp);
        assert_eq!(hp_gauges.len(), 1);
        assert_eq!(hp_gauges[0].value, 900.0);
        assert_eq!(hp_gauges[0].max_value, 1000.0);
    }

    #[test]
    fn nest_spawner_uses_the_configured_prefab_and_element() {
        let built = initialize(
            &water_slime_nest::new(),
            Master::RightPlayer,
            Vector3::ZERO,
            &[
                ("pve_water_slime_nest", "mass", 1.0),
                ("pve_water_slime_nest", "radius", 1.0),
                ("pve_water_slime_nest", "hp", 10.0),
            ],
        );
        let nest = started(&built);

        assert!(nest.get_element().native_has(ElementType::Water));
        assert!(nest.get_component::<Spawner>().is_some());
        assert_eq!(
            built
                .game_object
                .get_first_circle_collider()
                .and_then(|collider| collider.as_circle().map(|circle| circle.get_radius())),
            Some(1.0)
        );
    }

    /// What a session wires: two named boss magics and a `vinefan` that records how it was asked.
    struct StubParser {
        asked: RefCell<Vec<String>>,
    }

    struct StubMagic(i64);

    impl BossMagic for StubMagic {
        fn get_id(&self) -> i64 {
            self.0
        }
        fn is_spawn(&self) -> bool {
            false
        }
        fn cast(&self, _: &GameContext, _: Master, _: Vector3, _: Vector3) -> bool {
            true
        }
    }

    struct StubVineFan;

    impl VineFan for StubVineFan {
        fn run(&self, _: &GameContext, _: Master, _: Vector3, _: Vector3) {}
    }

    impl BossMagicParser for StubParser {
        fn parse_boss_magic(&self, magic_name: &str) -> Option<Rc<dyn BossMagic>> {
            self.asked.borrow_mut().push(magic_name.to_owned());
            (magic_name != "vine_toss").then(|| Rc::new(StubMagic(7)) as Rc<dyn BossMagic>)
        }

        fn parse_vine_fan(&self, magic_name: &str) -> Option<Rc<dyn VineFan>> {
            self.asked.borrow_mut().push(magic_name.to_owned());
            Some(Rc::new(StubVineFan))
        }
    }

    fn witch_rows(name: &'static str) -> Vec<(&'static str, &'static str, f64)> {
        vec![
            (name, "mass", 1.0),
            (name, "radius", 1.0),
            (name, "hp", 500.0),
        ]
    }

    fn install_parser(context: &GameContext) -> Rc<BossMagicParserService> {
        let service = Rc::new(BossMagicParserService {
            parser: Box::new(StubParser {
                asked: RefCell::new(Vec::new()),
            }),
        });
        context.insert_service(service.clone());
        service
    }

    #[test]
    fn vine_witch_builds_a_vine_witch_mob_with_its_magics_and_the_vinefan_lookup() {
        let context = context_with(&witch_rows("pve_vine_witch"));
        install_parser(&context);
        let witch = crate::game::domain::object::game_object::GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::PveVineWitch,
            Vector3::ZERO,
            &context,
        );

        vine_witch::new().initialize(&witch);
        witch.flush_components();

        let mob = witch.get_component::<VineWitchMob>().expect("a witch mob");
        // vine_toss resolved to nothing and is dropped, as `.filter(Objects::nonNull)` does.
        use crate::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::AsPveBossMob;
        assert_eq!(mob.as_pve_boss_mob().magics().len(), 1);
        assert_eq!(mob.get_max_hp(), 500);
        assert!(witch.get_component::<Spawner>().is_some());
        assert!(witch.get_element().native_has(ElementType::Nature));
    }

    #[test]
    fn vine_colony_asks_for_the_vine_magic_and_builds_a_plain_boss_mob() {
        let context = context_with(&witch_rows("vine_colony"));
        install_parser(&context);
        let colony = crate::game::domain::object::game_object::GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::PveVineColony,
            Vector3::ZERO,
            &context,
        );

        vine_colony::new().initialize(&colony);
        colony.flush_components();

        assert!(colony.get_component::<PVEBossMob>().is_some());
        assert!(colony.get_component::<VineWitchMob>().is_none());
    }

    #[test]
    fn a_boss_without_a_magic_parser_gets_an_empty_magic_list() {
        let built = initialize(
            &vine_colony::new(),
            Master::RightPlayer,
            Vector3::ZERO,
            &witch_rows("vine_colony"),
        );

        let boss = component::<PVEBossMob>(&built.game_object).expect("a boss mob");

        assert!(boss.magics().is_empty());
        assert_eq!(components_of::<Spawner>(&built.game_object).len(), 1);
    }

    mod with_the_database_parser {
        //! The production lookup: `DatabaseMagicParser` over every registered magic bean.

        use std::sync::Arc;

        use super::*;
        use crate::game::domain::magic::magic_registry::MagicRegistry;
        use crate::game::domain::magic::parser::database_magic_parser::{
            DatabaseMagicParser, MagicCatalog,
        };
        use crate::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::AsPveBossMob;
        use crate::game::domain::object::prefab::implement::pve::simple_pve_boss_initializer::DatabaseBossMagicParser;
        use crate::game::dto::magic_info_dto::MagicInfoDto;

        struct Rows;

        impl MagicCatalog for Rows {
            fn get_all_magic(&self) -> Vec<MagicInfoDto> {
                [(1, "vine_toss"), (2, "vine_colony"), (3, "vine_fan")]
                    .into_iter()
                    .map(|(id, name)| MagicInfoDto {
                        id: Some(id),
                        name: Some(name.to_string()),
                        element: Some(ElementType::Nature),
                    })
                    .collect()
            }

            fn find_user_magic_ids(
                &self,
                _: i64,
            ) -> Result<
                std::collections::HashSet<i64>,
                crate::game::domain::magic::parser::database_magic_parser::MagicCatalogError,
            > {
                Ok(std::collections::HashSet::new())
            }
        }

        fn parser() -> DatabaseBossMagicParser {
            DatabaseBossMagicParser::new(Arc::new(DatabaseMagicParser::new(
                Arc::new(Rows),
                Arc::new(MagicRegistry::standard()),
            )))
        }

        fn install(context: &GameContext) {
            context.insert_service(Rc::new(BossMagicParserService {
                parser: Box::new(parser()),
            }));
        }

        #[test]
        fn vine_witch_gets_vine_toss_and_vine_colony() {
            let context = context_with(&witch_rows("pve_vine_witch"));
            install(&context);
            let witch = crate::game::domain::object::game_object::GameObject::new_detached(
                Master::RightPlayer,
                PrefabType::PveVineWitch,
                Vector3::ZERO,
                &context,
            );

            vine_witch::new().initialize(&witch);
            witch.flush_components();

            let mob = witch.get_component::<VineWitchMob>().expect("a witch mob");
            let ids: Vec<i64> = mob
                .as_pve_boss_mob()
                .magics()
                .iter()
                .map(|magic| magic.get_id())
                .collect();
            assert_eq!(ids, [1, 2]);
            assert!(mob.has_vine_fan());
        }

        // Java asked for "vinefan" and "vine", neither of which is a bean, so neither boss cast.
        // Both servers now ask for the bean names.
        #[test]
        fn the_vine_fan_resolves_only_under_its_bean_name() {
            let parser = parser();
            assert!(parser.parse_vine_fan("vine_fan").is_some());
            assert!(parser.parse_vine_fan("vinefan").is_none());
            assert!(parser.parse_vine_fan("vine_toss").is_none());
        }

        #[test]
        fn vine_colony_gets_vine_toss() {
            let context = context_with(&witch_rows("vine_colony"));
            install(&context);
            let colony = crate::game::domain::object::game_object::GameObject::new_detached(
                Master::RightPlayer,
                PrefabType::PveVineColony,
                Vector3::ZERO,
                &context,
            );

            vine_colony::new().initialize(&colony);
            colony.flush_components();

            let boss = colony.get_component::<PVEBossMob>().expect("a boss mob");
            let ids: Vec<i64> = boss.magics().iter().map(|magic| magic.get_id()).collect();
            assert_eq!(ids, [1]);
        }
    }
}

/// `PveCorruptedSpiritPrefabInitializerTest` (the bean names are in the registration test above).
mod corrupted_spirits {
    use super::*;
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
    use crate::game::domain::object::component::mob::statemachine::attacker::self_destruct_mob::SelfDestructMob;
    use crate::game::domain::object::component::physic::z_physics::ZPhysics;

    fn rows() -> Vec<(&'static str, &'static str, f64)> {
        let mut rows = Vec::new();
        for spirit in ["pve_corrupted_vine_spirit", "pve_corrupted_wind_spirit"] {
            rows.extend([
                (spirit, "hp", 40.0),
                (spirit, "damage", 8.0),
                (spirit, "mass", 1.0),
                (spirit, "speed", 1.0),
                (spirit, "attack_interval", 1.0),
                (spirit, "attack_range", 1.5),
                (spirit, "radius", 0.4),
            ]);
        }
        rows
    }

    #[test]
    fn corrupted_vine_spirit_is_a_ground_melee_mob() {
        let built = initialize(
            &PveCorruptedVineSpiritPrefabInitializer,
            Master::RightPlayer,
            Vector3::new(14.0, 0.0, 5.0),
            &rows(),
        );
        built.game_object.flush_components();

        let go = &built.game_object;
        assert_eq!(
            go.get_component::<MeleeAttackMob>()
                .unwrap()
                .as_behavior_mob()
                .get_attack_range(),
            1.5
        );
        assert!(!go.get_component::<ZPhysics>().unwrap().is_aerial());
        assert!(go.get_element().native_has(ElementType::Nature));
    }

    #[test]
    fn corrupted_wind_spirit_is_an_aerial_self_destruct_mob() {
        let mut values = rows();
        values.push(("pve_corrupted_wind_spirit", "spawn_height", 4.5));
        let built = initialize(
            &PveCorruptedWindSpiritPrefabInitializer,
            Master::RightPlayer,
            Vector3::new(14.0, 0.0, 5.0),
            &values,
        );
        built.game_object.flush_components();

        let go = &built.game_object;
        assert!(go.get_component::<SelfDestructMob>().is_some());
        let physics = go.get_component::<ZPhysics>().unwrap();
        assert!(physics.is_aerial());
        go.get_game_context().set_delta_time(1.0);
        for _ in 0..10 {
            physics.apply_hover();
        }
        assert_eq!(go.get_position().y, 4.5);
        assert!(go.get_element().native_has(ElementType::Wind));
    }
}

/// `PveBrickGolemPrefabInitializerTest`.
mod brick_golem {
    use super::*;
    use crate::game::domain::object::component::mob::statemachine::attacker::pve_brick_golem_mob::PveBrickGolemMob;
    use crate::game::domain::parameter::game_object_key::GameObjectKey;
    use crate::game::domain::pve::pve_objective_target::PveObjectiveTarget;
    use crate::game::dto::Status;
    use crate::game::service::pve::pve_scenario_installer::PveScenarioInstaller;

    #[test]
    fn builds_a_stationary_rock_boss_from_its_own_parameter_object() {
        let rows = [
            ("pve_brick_golem", "hp", 4000.0),
            ("pve_brick_golem", "mass", -1.0),
            ("pve_brick_golem", "radius", 2.0),
            ("pve_brick_golem", "damage", 30.0),
            ("pve_brick_golem", "attack_interval", 4.0),
            ("pve_brick_golem", "attack_range", 12.0),
            ("pve_brick_golem", "effect_radius", 2.0),
            ("pve_brick_golem", "sub_damage", 12.0),
            ("pve_brick_golem", "sub_attack_interval", 3.0),
            ("pve_brick_golem", "sub_attack_range", 4.0),
        ];
        let built = initialize(
            &PveBrickGolemPrefabInitializer,
            Master::RightPlayer,
            Vector3::new(14.0, 0.0, 5.0),
            &rows,
        );
        let boss = &built.game_object;
        boss.set_status(Status::Idle);
        boss.flush_components();

        let mob = PveScenarioInstaller::find_health_mob(boss).expect("health mob");
        assert!(boss.get_component::<PveBrickGolemMob>().is_some());
        assert_eq!(mob.get_max_hp(), 4000);
        let golem = boss.get_component::<dyn Mob>().unwrap();
        assert_eq!(golem.get_speed().borrow().total(), 0.0);
        assert!(!boss.get_components::<dyn Collidable>().is_empty());
        assert!(boss.get_element().native_has(ElementType::Rock));
        assert!(boss.get_component::<Spawner>().is_none());
        assert!(boss.get_component::<dyn PveObjectiveTarget>().is_some());
        assert_eq!(
            PrefabType::PveBrickGolem.get_bean_name(),
            "pve_brick_golem_prefab"
        );
        assert_eq!(GameObjectKey::PveBrickGolem.db_name(), "pve_brick_golem");
    }
}
