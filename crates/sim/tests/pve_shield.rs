//! Port of `PveShieldTest`, against the real `PveShieldComponent` and `PveScenarioComponentsImpl`
//! (the part of the test that lives in the engine, attaching the shield, is also covered with a
//! stand-in in `pve_engine.rs`).
//!
//! Java mocks `GameContext` and stubs `createGameObject` to attach a `TestMob` and add the object
//! to a `world` list. Here a real test context runs a local prefab initializer that attaches a
//! `DummyMob`, and the objects an install creates are read from `game_objects_to_add`. The test
//! mob of the Java test has an empty `onDeath`; `DummyMob` destroys the object, which no
//! assertion here depends on.

use std::rc::Rc;
use std::sync::Arc;

use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::Component;
use ac_sim::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use ac_sim::game::domain::object::component::effect::statuseffect::dot_status_effect::DotStatusEffect;
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::component::mob::pve_scenario_components_impl::{
    PveScenarioComponentsImpl, SpawnerFactory,
};
use ac_sim::game::domain::object::component::mob::pve_shield_component::PveShieldComponent;
use ac_sim::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use ac_sim::game::domain::object::prefab::{PrefabInitializer, PrefabProvider, PrefabType};
use ac_sim::game::domain::object::{GameObjectRef, Vector3};
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::domain::pve::pve_install_object::PveInstallObject;
use ac_sim::game::domain::pve::pve_install_object_action::PveInstallObjectAction;
use ac_sim::game::domain::pve::pve_objective_target::is_terminal;
use ac_sim::game::domain::pve::pve_scenario::PveScenario;
use ac_sim::game::domain::pve::pve_scenario_action::PveScenarioAction;
use ac_sim::game::domain::pve::pve_scenario_event::PveScenarioEvent;
use ac_sim::game::domain::pve::pve_scenario_rules::PveScenarioRules;
use ac_sim::game::domain::pve::pve_shield::PveShield;
use ac_sim::game::domain::pve::pve_trigger_type::PveTriggerType;
use ac_sim::game::dto::{Effect, Master};
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::pve::pve_scenario_installer::PveScenarioInstaller;
use ac_sim::game::service::system::GameSystem;
use ac_sim::game::service::system::pve_script_system::PveScriptSystem;

/// The shield tests never set a spawner.
struct NoSpawners;

impl SpawnerFactory for NoSpawners {
    fn remove_spawner(&self, _game_object: &GameObjectRef) {}

    fn add_spawner(&self, _: &GameObjectRef, _: Option<PrefabType>, _: f32, _: i32) {
        panic!("no spawner expected");
    }
}

struct DummyMobPrefab;

impl PrefabInitializer for DummyMobPrefab {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ZapMouse
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.add_component_immediately(DummyMob::new(game_object, 100));
    }
}

struct Fixture {
    context: Rc<GameContext>,
    installer: Rc<PveScenarioInstaller>,
    destroyed: Vec<GameObjectRef>,
}

impl Fixture {
    fn new() -> Self {
        let mut provider = PrefabProvider::new();
        provider.register(
            PrefabType::ZapMouse.get_bean_name(),
            Arc::new(DummyMobPrefab),
        );
        let context = GameContext::for_test_with(Parameters::empty(), Arc::new(provider));
        let installer = Rc::new(PveScenarioInstaller::new());
        installer.set_components(Rc::new(PveScenarioComponentsImpl::new(Rc::new(NoSpawners))));
        installer.install(&[], &context);
        Self {
            context,
            installer,
            destroyed: Vec::new(),
        }
    }

    fn install(&self, installer_id: &str) -> GameObjectRef {
        self.installer.install_one(
            &PveInstallObject {
                installer_id: installer_id.to_owned(),
                prefab_type: PrefabType::ZapMouse,
                master: Master::RightPlayer,
                position: Vector3::ZERO,
                max_hp: None,
            },
            &self.context,
        )
    }

    fn system(&self, shields: Vec<PveShield>, events: Vec<PveScenarioEvent>) -> PveScriptSystem {
        let mut scenario = PveScenario::without_shields(
            vec!["boss".to_owned()],
            vec![],
            events,
            PveScenarioRules::default_rules(),
        );
        scenario.shields = shields;
        let mut system = PveScriptSystem::new();
        system.set_scenario(scenario);
        system.set_installer(self.installer.clone());
        system.set_runtime(self.installer.get_runtime());
        system.set_components(Rc::new(PveScenarioComponentsImpl::new(Rc::new(NoSpawners))));
        system
    }

    /// The objects an install created and nobody destroyed (Java's `world`).
    fn world(&self) -> Vec<GameObjectRef> {
        self.context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .into_iter()
            .filter(|object| !self.destroyed.iter().any(|gone| Rc::ptr_eq(gone, object)))
            .collect()
    }

    // One frame: the system attaches components, then the world flushes the new component.
    fn tick(&self, system: &mut PveScriptSystem) {
        system.update(&self.context);
        for object in self.world() {
            object.flush_components();
        }
        for object in self.world() {
            for shield in object.get_components::<PveShieldComponent>() {
                shield.update();
            }
        }
    }

    fn destroy(&mut self, game_object: &GameObjectRef) {
        game_object.destroy();
        self.destroyed.push(game_object.clone());
    }
}

fn shield(installer_id: &str, source: &str) -> PveShield {
    PveShield {
        installer_id: installer_id.to_owned(),
        source_installer_id: source.to_owned(),
    }
}

fn mob(game_object: &GameObjectRef) -> Rc<dyn Mob> {
    game_object.get_component::<dyn Mob>().unwrap()
}

fn hp(game_object: &GameObjectRef) -> i32 {
    mob(game_object).get_hp()
}

fn hit(game_object: &GameObjectRef, damage: i32) {
    mob(game_object).on_damaged(AttackInfo::new(damage, ElementType::None));
}

#[test]
fn shield_is_down_while_no_source_has_been_installed() {
    let f = Fixture::new();
    let boss = f.install("boss");
    let mut system = f.system(vec![shield("boss", "pillar")], vec![]);
    f.tick(&mut system);

    hit(&boss, 10);

    assert_eq!(hp(&boss), 90);
    assert!(!boss.get_effects().contains(&Effect::Bubble));
}

#[test]
fn shield_blocks_every_damage_path_while_a_source_is_alive() {
    let f = Fixture::new();
    let boss = f.install("boss");
    f.install("pillar");
    let mut system = f.system(vec![shield("boss", "pillar")], vec![]);
    f.tick(&mut system);

    hit(&boss, 10); // direct and area hits
    mob(&boss).on_damaged_with_delay(AttackInfo::new(10, ElementType::Fire), 0.5);
    mob(&boss).apply_damage(AttackInfo::new(10, ElementType::Fire)); // DOT, Snared, fall
    f.context.set_delta_time(1.0);
    let burn = DotStatusEffect::new(
        &boss,
        1.0,
        10,
        ElementType::Fire,
        StatusEffectKey::DotDealBurn,
    );
    burn.update();

    assert_eq!(hp(&boss), 100);
    assert!(boss.get_effects().contains(&Effect::Bubble));
}

#[test]
fn healing_is_not_blocked() {
    let f = Fixture::new();
    let boss = f.install("boss");
    f.install("pillar");
    let mut system = f.system(vec![shield("boss", "pillar")], vec![]);
    f.tick(&mut system);
    mob(&boss).drain_hp_above_fraction(0.5);
    assert_eq!(hp(&boss), 50);

    mob(&boss).apply_damage(AttackInfo::new(-5, ElementType::None));

    assert_eq!(hp(&boss), 55);
}

#[test]
fn destroying_the_only_source_drops_the_shield_and_boss_can_be_killed() {
    let mut f = Fixture::new();
    let boss = f.install("boss");
    let pillar = f.install("pillar");
    let mut system = f.system(vec![shield("boss", "pillar")], vec![]);
    f.tick(&mut system);
    hit(&boss, 10);
    assert_eq!(hp(&boss), 100);

    f.destroy(&pillar);
    f.tick(&mut system);
    hit(&boss, 30);

    assert_eq!(hp(&boss), 70);
    assert!(!boss.get_effects().contains(&Effect::Bubble));
    hit(&boss, 70);
    assert!(hp(&boss) <= 0);
}

#[test]
fn a_source_installed_later_by_an_install_object_action_raises_the_shield_again() {
    let mut f = Fixture::new();
    let boss = f.install("boss");
    let pillar = f.install("pillar");
    let respawn = PveScenarioEvent {
        id: "respawn".to_owned(),
        trigger_type: PveTriggerType::InstallerDestroyed,
        value: 0,
        target_installer_id: Some("pillar".to_owned()),
        speaker_installer_id: None,
        key: Some("k".to_owned()),
        lines: vec![],
        actions: vec![PveScenarioAction::InstallObject(PveInstallObjectAction {
            installer_id: "pillar".to_owned(),
            prefab_type: PrefabType::ZapMouse,
            position_x: 0,
            position_z: 0,
            max_hp: None,
        })],
    };
    let mut system = f.system(vec![shield("boss", "pillar")], vec![respawn]);
    f.tick(&mut system);

    f.destroy(&pillar);
    // The destroyed trigger and its InstallObject action run in this same update, so the new
    // pillar is installed before the next damage attempt.
    f.tick(&mut system);
    let installed = f.installer.get_installed_object(&f.context, Some("pillar"));
    assert!(!Rc::ptr_eq(&installed.unwrap(), &pillar));
    hit(&boss, 10);

    assert_eq!(hp(&boss), 100);
    assert!(boss.get_effects().contains(&Effect::Bubble));
}

#[test]
fn shield_stays_up_while_another_source_is_alive() {
    let mut f = Fixture::new();
    let boss = f.install("boss");
    let pillar_a = f.install("pillar_a");
    f.install("pillar_b");
    let mut system = f.system(
        vec![shield("boss", "pillar_a"), shield("boss", "pillar_b")],
        vec![],
    );
    f.tick(&mut system);

    f.destroy(&pillar_a);
    f.tick(&mut system);
    hit(&boss, 10);

    assert_eq!(hp(&boss), 100);
    assert!(boss.get_effects().contains(&Effect::Bubble));
}

#[test]
fn a_source_that_is_an_objective_itself_can_be_damaged_and_the_shielded_boss_still_counts() {
    let f = Fixture::new();
    let boss = f.install("boss");
    let pillar = f.install("pillar");
    let mut system = f.system(vec![shield("boss", "pillar")], vec![]);
    f.tick(&mut system);

    hit(&pillar, 10);
    assert_eq!(hp(&pillar), 90);
    assert!(!is_terminal(Some(&boss)));
    hit(&boss, 50);
    assert!(!is_terminal(Some(&boss)));
    assert_eq!(hp(&boss), 100);
}

#[test]
fn scenario_without_shield_rows_takes_damage_as_before() {
    let f = Fixture::new();
    let boss = f.install("boss");
    f.install("pillar");
    let mut system = f.system(vec![], vec![]);
    f.tick(&mut system);

    hit(&boss, 10);
    mob(&boss).apply_damage(AttackInfo::new(10, ElementType::None));

    assert_eq!(hp(&boss), 80);
    assert!(!boss.get_effects().contains(&Effect::Bubble));
}
