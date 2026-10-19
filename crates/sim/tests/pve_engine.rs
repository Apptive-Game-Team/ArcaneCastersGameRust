//! Ports of `PveScriptSystemTest`, `PveObjectiveSystemTest`, `PveResultCheckerTest`,
//! `PveScenarioInstallerTest`, `PveShieldTest` (the part that lives in the engine: attaching the
//! shield) and `PveLoopTest` (through `PveMatch`).
//!
//! Java mocks `GameContext`/`SessionObject` and stubs `createGameObject` to attach a `TestMob`;
//! here a real test context runs a local prefab initializer for the same effect. `Mob`,
//! `Spawner`, `PveShieldComponent` and `TimedSelfDestroyer` are not ported yet, so local test
//! components stand in for them behind `PveHealthMob` and `PveScenarioComponents`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use ac_sim::component_interfaces;
use ac_sim::game::domain::object::component::{Component, ComponentBase};
use ac_sim::game::domain::object::prefab::{PrefabInitializer, PrefabProvider, PrefabType};
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::domain::pve::pve_health_mob::PveHealthMob;
use ac_sim::game::domain::pve::pve_install_object::PveInstallObject;
use ac_sim::game::domain::pve::pve_install_object_action::PveInstallObjectAction;
use ac_sim::game::domain::pve::pve_objective_target::PveObjectiveTarget;
use ac_sim::game::domain::pve::pve_scenario::PveScenario;
use ac_sim::game::domain::pve::pve_scenario_action::PveScenarioAction;
use ac_sim::game::domain::pve::pve_scenario_event::PveScenarioEvent;
use ac_sim::game::domain::pve::pve_scenario_rules::PveScenarioRules;
use ac_sim::game::domain::pve::pve_set_bgm_action::PveSetBgmAction;
use ac_sim::game::domain::pve::pve_set_spawner_action::PveSetSpawnerAction;
use ac_sim::game::domain::pve::pve_shield::PveShield;
use ac_sim::game::domain::pve::pve_spawn_wave_action::PveSpawnWaveAction;
use ac_sim::game::domain::pve::pve_trigger_type::PveTriggerType;
use ac_sim::game::domain::pve::pve_win_condition::PveWinCondition;
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::dto::Master;
use ac_sim::game::dto::pve::pve_objective_dto::{
    PveObjectiveDto, PveWinCondition as PveWinConditionDto,
};
use ac_sim::game::dto::pve::pve_script_event_dto::PveScriptEventDto;
use ac_sim::game::dto::pve::pve_state_dto::PveStateDto;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::pve::pve_match::{DEFAULT_SCENARIO_ID, PveMatch};
use ac_sim::game::service::pve::pve_scenario_components::PveScenarioComponents;
use ac_sim::game::service::pve::pve_scenario_installer::{PveScenarioInstaller, RuntimeState};
use ac_sim::game::service::pve::pve_scenario_registry::{
    PveScenarioRegistry, PveScenarioSource, PveScenarioSourceError,
};
use ac_sim::game::service::pve::pve_session_sink::PveSessionSink;
use ac_sim::game::service::pve_result_checker::PveResultChecker;
use ac_sim::game::service::system::GameSystem;
use ac_sim::game::service::system::pve_objective_system::PveObjectiveSystem;
use ac_sim::game::service::system::pve_script_system::{PveScriptSystem, REPLAY_SECONDS};

// ---- fixtures ----

struct TestMob {
    base: ComponentBase,
    hp: Cell<i32>,
    max_hp: Cell<i32>,
    spawner: bool,
}

impl TestMob {
    fn new(game_object: &GameObject, max_hp: i32, spawner: bool) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            hp: Cell::new(max_hp),
            max_hp: Cell::new(max_hp),
            spawner,
        })
    }
}

impl Component for TestMob {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
    component_interfaces!(PveHealthMob);
}

impl PveHealthMob for TestMob {
    fn get_hp(&self) -> i32 {
        self.hp.get()
    }
    fn get_max_hp(&self) -> i32 {
        self.max_hp.get()
    }
    fn override_max_hp(&self, new_max_hp: i32) {
        if new_max_hp <= 0 {
            return;
        }
        self.max_hp.set(new_max_hp);
        self.hp.set(new_max_hp);
    }
    fn is_spawner(&self) -> bool {
        self.spawner
    }
}

struct TestBossMob {
    base: ComponentBase,
    hp: Cell<i32>,
    max_hp: Cell<i32>,
}

impl TestBossMob {
    fn new(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            hp: Cell::new(max_hp),
            max_hp: Cell::new(max_hp),
        })
    }
}

impl Component for TestBossMob {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
    component_interfaces!(PveHealthMob, PveObjectiveTarget);
}

impl PveHealthMob for TestBossMob {
    fn get_hp(&self) -> i32 {
        self.hp.get()
    }
    fn get_max_hp(&self) -> i32 {
        self.max_hp.get()
    }
    fn override_max_hp(&self, new_max_hp: i32) {
        if new_max_hp <= 0 {
            return;
        }
        self.max_hp.set(new_max_hp);
        self.hp.set(new_max_hp);
    }
    fn is_objective_target(&self) -> bool {
        true
    }
}

impl PveObjectiveTarget for TestBossMob {
    fn is_terminal(&self) -> bool {
        self.hp.get() <= 0
    }
}

struct TestLifetime {
    base: ComponentBase,
}

impl Component for TestLifetime {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
}

/// `ZapMouse` gets a plain mob, `PveNatureSlimeNest` a spawner then a boss mob (the order the
/// real boss prefab uses), `FireSlime` a mob and a lifetime component.
struct TestPrefab {
    prefab_type: PrefabType,
    max_hp: i32,
}

impl PrefabInitializer for TestPrefab {
    fn prefab_type(&self) -> PrefabType {
        self.prefab_type
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        match self.prefab_type {
            PrefabType::PveNatureSlimeNest => {
                game_object.add_component_immediately(TestMob::new(game_object, 0, true));
                game_object.add_component_immediately(TestBossMob::new(game_object, self.max_hp));
            }
            PrefabType::FireSlime => {
                game_object.add_component_immediately(TestMob::new(
                    game_object,
                    self.max_hp,
                    false,
                ));
                game_object.add_component_immediately(Rc::new(TestLifetime {
                    base: ComponentBase::new(game_object),
                }));
            }
            _ => {
                game_object.add_component_immediately(TestMob::new(
                    game_object,
                    self.max_hp,
                    false,
                ));
            }
        }
    }
}

fn new_context() -> Rc<GameContext> {
    let mut provider = PrefabProvider::new();
    for (prefab_type, max_hp) in [
        (PrefabType::ZapMouse, 100),
        (PrefabType::PveNatureSlimeNest, 1000),
        (PrefabType::FireSlime, 100),
    ] {
        provider.register(
            prefab_type.get_bean_name(),
            Arc::new(TestPrefab {
                prefab_type,
                max_hp,
            }),
        );
    }
    let context = GameContext::for_test_with(Parameters::empty(), Arc::new(provider));
    context.set_tick_rate(20).unwrap();
    context
}

#[derive(Debug, Clone, PartialEq)]
enum Sent {
    Objective(PveObjectiveDto),
    Script(PveScriptEventDto),
    State(PveStateDto),
}

#[derive(Default)]
struct RecordingSink {
    sent: RefCell<Vec<(i64, Sent)>>,
}

impl RecordingSink {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }
    fn objectives_to(&self, user_id: i64) -> Vec<PveObjectiveDto> {
        self.sent
            .borrow()
            .iter()
            .filter_map(|(to, sent)| match sent {
                Sent::Objective(dto) if *to == user_id => Some(dto.clone()),
                _ => None,
            })
            .collect()
    }
    fn events_to(&self, user_id: i64) -> Vec<PveScriptEventDto> {
        self.sent
            .borrow()
            .iter()
            .filter_map(|(to, sent)| match sent {
                Sent::Script(dto) if *to == user_id => Some(dto.clone()),
                _ => None,
            })
            .collect()
    }
    fn states_to(&self, user_id: i64) -> Vec<PveStateDto> {
        self.sent
            .borrow()
            .iter()
            .filter_map(|(to, sent)| match sent {
                Sent::State(dto) if *to == user_id => Some(dto.clone()),
                _ => None,
            })
            .collect()
    }
    fn len(&self) -> usize {
        self.sent.borrow().len()
    }
    fn clear(&self) {
        self.sent.borrow_mut().clear();
    }
}

impl PveSessionSink for RecordingSink {
    fn get_left_user_id(&self) -> i64 {
        1
    }
    fn get_right_user_id(&self) -> i64 {
        2
    }
    fn send_objective(&self, user_id: i64, dto: &PveObjectiveDto) {
        self.sent
            .borrow_mut()
            .push((user_id, Sent::Objective(dto.clone())));
    }
    fn send_script_event(&self, user_id: i64, dto: &PveScriptEventDto) {
        self.sent
            .borrow_mut()
            .push((user_id, Sent::Script(dto.clone())));
    }
    fn send_state(&self, user_id: i64, dto: &PveStateDto) {
        self.sent
            .borrow_mut()
            .push((user_id, Sent::State(dto.clone())));
    }
}

type ShieldUp = Rc<dyn Fn() -> bool>;

#[derive(Default)]
struct TestComponents {
    shields: RefCell<Vec<(GameObjectRef, ShieldUp)>>,
    spawners_added: RefCell<Vec<(Option<PrefabType>, f32, i32)>>,
    fail_add_spawner: Cell<bool>,
}

impl PveScenarioComponents for TestComponents {
    fn remove_lifetime_components(&self, game_object: &GameObjectRef) {
        for lifetime in game_object.get_components::<TestLifetime>() {
            game_object.remove_component(&*lifetime);
        }
    }

    fn remove_spawner(&self, game_object: &GameObjectRef) {
        for mob in game_object.get_components::<TestMob>() {
            if mob.spawner {
                game_object.remove_component(&*mob);
            }
        }
    }

    fn add_spawner(
        &self,
        game_object: &GameObjectRef,
        prefab_type: Option<PrefabType>,
        interval_seconds: f32,
        count: i32,
    ) {
        if self.fail_add_spawner.get() {
            panic!("missing parameter row");
        }
        self.spawners_added
            .borrow_mut()
            .push((prefab_type, interval_seconds, count));
        game_object.add_component(TestMob::new(game_object, 0, true));
    }

    fn add_shield(&self, game_object: &GameObjectRef, shield_up: Rc<dyn Fn() -> bool>) {
        self.shields
            .borrow_mut()
            .push((game_object.clone(), shield_up));
    }
}

fn event(
    id: &str,
    trigger_type: PveTriggerType,
    value: i32,
    target: Option<&str>,
    lines: &[&str],
    actions: Vec<PveScenarioAction>,
) -> PveScenarioEvent {
    PveScenarioEvent {
        id: id.to_owned(),
        trigger_type,
        value,
        target_installer_id: target.map(str::to_owned),
        speaker_installer_id: None,
        key: Some(format!("key.{id}")),
        lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        actions,
    }
}

fn scenario(events: Vec<PveScenarioEvent>) -> PveScenario {
    PveScenario::without_shields(vec![], vec![], events, PveScenarioRules::default_rules())
}

struct Fixture {
    context: Rc<GameContext>,
    sink: Rc<RecordingSink>,
    components: Rc<TestComponents>,
    installer: Rc<PveScenarioInstaller>,
    system: PveScriptSystem,
}

fn fixture(scenario: PveScenario) -> Fixture {
    let context = new_context();
    let sink = RecordingSink::new();
    let components = Rc::new(TestComponents::default());
    let installer = Rc::new(PveScenarioInstaller::new());
    installer.set_components(components.clone());
    installer.install(&[], &context);
    let mut system = PveScriptSystem::new();
    system.set_scenario(scenario);
    system.set_installer(installer.clone());
    system.set_runtime(installer.get_runtime());
    system.set_sink(sink.clone());
    system.set_components(components.clone());
    Fixture {
        context,
        sink,
        components,
        installer,
        system,
    }
}

impl Fixture {
    fn update_at(&mut self, frame_num: i32) {
        self.context.set_frame_num(frame_num);
        self.system.update(&self.context);
    }

    fn install(
        &self,
        installer_id: &str,
        prefab_type: PrefabType,
        max_hp: Option<i32>,
    ) -> GameObjectRef {
        self.installer.install_one(
            &PveInstallObject {
                installer_id: installer_id.to_owned(),
                prefab_type,
                master: Master::RightPlayer,
                position: Vector3::ZERO,
                max_hp,
            },
            &self.context,
        )
    }

    fn world(&self) -> Vec<GameObjectRef> {
        self.context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
    }
}

fn mob_of(game_object: &GameObjectRef) -> Rc<dyn PveHealthMob> {
    PveScenarioInstaller::find_health_mob(game_object).expect("health mob")
}

fn damage(game_object: &GameObjectRef, amount: i32) {
    let boss = game_object.get_component::<TestBossMob>();
    if let Some(boss) = boss {
        boss.hp.set(boss.hp.get() - amount);
        return;
    }
    let mob = game_object.get_component::<TestMob>().expect("mob");
    mob.hp.set(mob.hp.get() - amount);
}

// ---- PveScriptSystemTest: trigger types ----

#[test]
fn frame_num_gte_fires_once_the_frame_is_reached() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        100,
        None,
        &["hi"],
        vec![],
    )]));

    f.update_at(50);
    assert_eq!(f.sink.len(), 0);

    f.update_at(100);
    assert_eq!(f.sink.len(), 2);
}

#[test]
fn seconds_gte_fires_once_elapsed_frames_cover_the_seconds() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::SecondsGte,
        5,
        None,
        &["hi"],
        vec![],
    )]));

    f.update_at(5 * 20 - 1);
    assert_eq!(f.sink.len(), 0);

    f.update_at(5 * 20);
    assert_eq!(f.sink.len(), 2);
}

// FrameNumGte values were written for 20 FPS, so 20 means one second at any tick rate.
#[test]
fn frame_num_gte_counts_twenty_fps_frames_at_any_tick_rate() {
    for tick_rate in [20, 60] {
        let mut f = fixture(scenario(vec![event(
            "e1",
            PveTriggerType::FrameNumGte,
            20,
            None,
            &["hi"],
            vec![],
        )]));
        f.context.set_tick_rate(tick_rate).unwrap();

        let mut fired_at_frame = -1;
        let mut frame = 1;
        while frame <= 2 * tick_rate && fired_at_frame < 0 {
            f.update_at(frame);
            if f.sink.len() > 0 {
                fired_at_frame = frame;
            }
            frame += 1;
        }

        assert_eq!(fired_at_frame, tick_rate);
    }
}

#[test]
fn installer_hp_percent_lte_fires_only_once_hp_drops_to_threshold() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerHpPercentLte,
        20,
        Some("boss"),
        &["low hp"],
        vec![],
    )]));
    let boss = f.install("boss", PrefabType::ZapMouse, None);

    f.update_at(0);
    assert_eq!(f.sink.len(), 0);

    damage(&boss, 50);
    f.update_at(1);
    assert_eq!(f.sink.len(), 0);

    damage(&boss, 30);
    f.update_at(2);
    assert_eq!(f.sink.len(), 2);
}

#[test]
fn installer_hp_percent_lte_does_not_fire_at_zero_hp_or_before_the_installer_exists() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerHpPercentLte,
        100,
        Some("boss"),
        &["low hp"],
        vec![],
    )]));
    f.update_at(0);
    assert_eq!(f.sink.len(), 0);
}

#[test]
fn installer_hp_percent_lte_ignores_a_dead_installer() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerHpPercentLte,
        100,
        Some("boss"),
        &["low hp"],
        vec![],
    )]));
    let boss = f.install("boss", PrefabType::ZapMouse, None);
    damage(&boss, 100);
    f.update_at(0);
    assert_eq!(f.sink.len(), 0);
}

#[test]
fn installer_destroyed_fires_once_the_object_is_destroyed() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerDestroyed,
        0,
        Some("boss"),
        &["dead"],
        vec![],
    )]));
    let boss = f.install("boss", PrefabType::ZapMouse, None);

    f.update_at(0);
    assert_eq!(f.sink.len(), 0);

    boss.destroy();
    f.update_at(1);
    assert_eq!(f.sink.len(), 2);
}

#[test]
fn installer_destroyed_fires_for_a_terminal_objective_target() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerDestroyed,
        0,
        Some("boss"),
        &["dead"],
        vec![],
    )]));
    let boss = f.install("boss", PrefabType::PveNatureSlimeNest, None);

    f.update_at(0);
    assert_eq!(f.sink.len(), 0);

    damage(&boss, 1000);
    f.update_at(1);
    assert_eq!(f.sink.len(), 2);
}

// An object that only has not joined the world list yet (it does one frame late) is not destroyed.
#[test]
fn installer_destroyed_does_not_fire_for_an_object_not_yet_in_the_world_list() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerDestroyed,
        0,
        Some("boss"),
        &["dead"],
        vec![],
    )]));
    f.install("boss", PrefabType::ZapMouse, None);
    assert!(
        f.context
            .get_game_session_data()
            .game_objects_ref()
            .is_empty()
    );

    f.update_at(0);
    assert_eq!(f.sink.len(), 0);
}

#[test]
fn installer_destroyed_does_not_fire_before_the_installer_exists() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerDestroyed,
        0,
        Some("boss"),
        &["dead"],
        vec![],
    )]));
    f.update_at(0);
    assert_eq!(f.sink.len(), 0);
}

// ---- dialogue ----

#[test]
fn does_not_send_dialogue_when_the_event_has_no_lines() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![],
    )]));
    f.update_at(0);
    assert_eq!(f.sink.len(), 0);
}

#[test]
fn every_event_fires_at_most_once() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &["hi"],
        vec![],
    )]));
    f.update_at(0);
    f.update_at(0);
    f.update_at(0);
    assert_eq!(f.sink.len(), 2);
}

#[test]
fn the_speaker_object_id_comes_from_the_runtime() {
    let mut speaking = event("e1", PveTriggerType::FrameNumGte, 0, None, &["hi"], vec![]);
    speaking.speaker_installer_id = Some("boss".to_owned());
    let mut f = fixture(scenario(vec![speaking]));
    let boss = f.install("boss", PrefabType::ZapMouse, None);
    f.update_at(0);
    assert_eq!(f.sink.events_to(1)[0].speaker_object_id, boss.get_id());

    let mut nobody = event("e1", PveTriggerType::FrameNumGte, 0, None, &["hi"], vec![]);
    nobody.speaker_installer_id = Some("missing".to_owned());
    let mut f = fixture(scenario(vec![nobody]));
    f.update_at(0);
    assert_eq!(f.sink.events_to(1)[0].speaker_object_id, -1);
}

// ---- actions ----

#[test]
fn spawn_wave_spawns_count_objects_spread_on_x_belonging_to_right_player() {
    let action = PveScenarioAction::SpawnWave(PveSpawnWaveAction {
        prefab_type: PrefabType::ZapMouse,
        count: 3,
        position_x: 14,
        position_z: 5,
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![action],
    )]));

    f.update_at(0);

    let world = f.world();
    assert_eq!(world.len(), 3);
    assert!(
        world
            .iter()
            .all(|go| go.get_master() == Master::RightPlayer)
    );
    assert!(world.iter().all(|go| go.get_type() == PrefabType::ZapMouse));
    let mut xs: Vec<f32> = world.iter().map(|go| go.get_position().x).collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs, vec![13.5, 14.0, 14.5]);
    assert!(world.iter().all(|go| go.get_position().z == 5.0));
}

#[test]
fn install_object_action_registers_under_its_installer_id_and_overrides_hp() {
    let action = PveScenarioAction::InstallObject(PveInstallObjectAction {
        installer_id: "adds".to_owned(),
        prefab_type: PrefabType::ZapMouse,
        position_x: 14,
        position_z: 7,
        max_hp: Some(250),
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![action],
    )]));

    f.update_at(0);

    let installed = f
        .installer
        .get_installed_object(&f.context, Some("adds"))
        .expect("installed");
    assert_eq!(mob_of(&installed).get_max_hp(), 250);
    assert_eq!(installed.get_position(), Vector3::new(14.0, 0.0, 7.0));
}

#[test]
fn set_spawner_replaces_the_existing_spawner() {
    let action = PveScenarioAction::SetSpawner(PveSetSpawnerAction {
        installer_id: "boss".to_owned(),
        count: 5,
        prefab_type: Some(PrefabType::ZapMouse),
        interval_seconds: Some(3.0),
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![action],
    )]));
    let boss = f.install("boss", PrefabType::PveNatureSlimeNest, None);
    let original = boss
        .get_components::<TestMob>()
        .into_iter()
        .find(|mob| mob.spawner)
        .expect("spawner");

    f.update_at(0);
    boss.flush_components();

    let spawners: Vec<_> = boss
        .get_components::<TestMob>()
        .into_iter()
        .filter(|mob| mob.spawner)
        .collect();
    assert_eq!(spawners.len(), 1);
    assert!(!Rc::ptr_eq(&spawners[0], &original));
    assert_eq!(
        f.components.spawners_added.borrow().as_slice(),
        &[(Some(PrefabType::ZapMouse), 3.0, 5)]
    );
}

#[test]
fn set_spawner_without_an_interval_uses_the_spawner_default() {
    let action = PveScenarioAction::SetSpawner(PveSetSpawnerAction {
        installer_id: "boss".to_owned(),
        count: 1,
        prefab_type: Some(PrefabType::ZapMouse),
        interval_seconds: None,
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![action],
    )]));
    f.install("boss", PrefabType::PveNatureSlimeNest, None);
    f.update_at(0);
    assert_eq!(f.components.spawners_added.borrow()[0].1, 2.0);
}

#[test]
fn set_spawner_with_zero_count_removes_the_spawner_without_replacing() {
    let action = PveScenarioAction::SetSpawner(PveSetSpawnerAction {
        installer_id: "boss".to_owned(),
        count: 0,
        prefab_type: None,
        interval_seconds: None,
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![action],
    )]));
    let boss = f.install("boss", PrefabType::PveNatureSlimeNest, None);

    f.update_at(0);
    boss.flush_components();

    assert!(
        boss.get_components::<TestMob>()
            .iter()
            .all(|mob| !mob.spawner)
    );
    assert!(f.components.spawners_added.borrow().is_empty());
}

// A real PVE boss gets its Spawner (a Mob with hp 0) before its boss mob, so the hp trigger and
// the max_hp override must look past the first Mob component.
#[test]
fn hp_override_and_hp_trigger_use_the_boss_mob_not_the_spawner_added_before_it() {
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::InstallerHpPercentLte,
        50,
        Some("boss"),
        &["half"],
        vec![],
    )]));
    let boss = f.install("boss", PrefabType::PveNatureSlimeNest, Some(200));

    let boss_mob = boss.get_component::<TestBossMob>().unwrap();
    assert_eq!(boss_mob.get_max_hp(), 200);
    let spawner = boss
        .get_components::<TestMob>()
        .into_iter()
        .find(|mob| mob.spawner)
        .unwrap();
    assert_eq!(spawner.get_max_hp(), 0);

    f.update_at(0);
    assert_eq!(f.sink.len(), 0);

    damage(&boss, 100);
    f.update_at(1);
    assert_eq!(f.sink.len(), 2);
}

// A broken action is logged and skipped: the event's next action and the match go on.
#[test]
fn a_failing_action_does_not_stop_the_next_action() {
    let failing = PveScenarioAction::SetSpawner(PveSetSpawnerAction {
        installer_id: "boss".to_owned(),
        count: 2,
        prefab_type: Some(PrefabType::ZapMouse),
        interval_seconds: None,
    });
    let wave = PveScenarioAction::SpawnWave(PveSpawnWaveAction {
        prefab_type: PrefabType::ZapMouse,
        count: 2,
        position_x: 14,
        position_z: 7,
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![failing, wave],
    )]));
    f.install("boss", PrefabType::PveNatureSlimeNest, None);
    let before = f.world().len();
    f.components.fail_add_spawner.set(true);

    f.update_at(0);

    assert_eq!(f.world().len(), before + 2);
}

#[test]
fn a_prefab_without_an_initializer_does_not_stop_the_script() {
    // Only ZapMouse, PveNatureSlimeNest and FireSlime are registered in this test context.
    let action = PveScenarioAction::SpawnWave(PveSpawnWaveAction {
        prefab_type: PrefabType::WaterSlime,
        count: 1,
        position_x: 1,
        position_z: 1,
    });
    let mut f = fixture(scenario(vec![event(
        "e1",
        PveTriggerType::FrameNumGte,
        0,
        None,
        &[],
        vec![action],
    )]));
    // The strict hooks of a production context drop the object; the lenient test hooks start it
    // bare. Either way the event is spent and the match goes on.
    f.update_at(0);
    f.update_at(1);
    assert_eq!(f.world().len(), 1);
}

// ---- seq and replay ----

fn system_with_two_seconds_events() -> Fixture {
    fixture(scenario(vec![
        event(
            "e1",
            PveTriggerType::FrameNumGte,
            10,
            None,
            &["one"],
            vec![],
        ),
        event("silent", PveTriggerType::FrameNumGte, 10, None, &[], vec![]),
        event(
            "e2",
            PveTriggerType::FrameNumGte,
            20,
            None,
            &["two"],
            vec![],
        ),
        event(
            "e3",
            PveTriggerType::FrameNumGte,
            300,
            None,
            &["three"],
            vec![],
        ),
    ]))
}

#[test]
fn numbers_events_with_lines_from_one_and_skips_events_without_lines() {
    let mut f = system_with_two_seconds_events();
    for frame in [10, 20, 300] {
        f.update_at(frame);
    }

    let sent = f.sink.events_to(1);
    assert_eq!(
        sent.iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(
        sent.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
        vec!["key.e1", "key.e2", "key.e3"]
    );
    assert_eq!(
        f.sink
            .events_to(2)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
}

#[test]
fn replays_only_newer_and_recent_events_in_order_to_the_asking_user() {
    let mut f = system_with_two_seconds_events();
    for frame in [10, 20] {
        f.update_at(frame);
    }
    f.sink.clear();

    f.context.set_frame_num(30);
    f.system.send_recent_events_to(&f.context, 7, 0);
    assert_eq!(
        f.sink
            .events_to(7)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(f.sink.events_to(1).is_empty());
    assert!(f.sink.events_to(2).is_empty());

    f.sink.clear();
    f.system.send_recent_events_to(&f.context, 7, 1);
    assert_eq!(
        f.sink
            .events_to(7)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>(),
        vec![2]
    );

    f.sink.clear();
    f.system.send_recent_events_to(&f.context, 7, 2);
    assert_eq!(f.sink.len(), 0);
}

#[test]
fn does_not_replay_events_older_than_the_replay_window() {
    let mut f = system_with_two_seconds_events();
    for frame in [10, 20] {
        f.update_at(frame);
    }
    f.sink.clear();
    // The window is counted in the session's tick rate, not in a fixed 20.
    let window = REPLAY_SECONDS * f.context.get_tick_rate();

    // seq 1 was sent at frame 10, seq 2 at frame 20: only seq 2 is still inside the window.
    f.context.set_frame_num(10 + window + 1);
    f.system.send_recent_events_to(&f.context, 7, 0);
    assert_eq!(
        f.sink
            .events_to(7)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>(),
        vec![2]
    );

    // The next live event keeps counting after the replayed ones were pruned.
    f.sink.clear();
    f.update_at(300);
    assert_eq!(
        f.sink
            .events_to(1)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>(),
        vec![3]
    );
}

// ---- state channels ----

fn bgm(key: Option<&str>) -> PveScenarioAction {
    PveScenarioAction::SetBgm(PveSetBgmAction {
        bgm_key: key.map(str::to_owned),
    })
}

fn fixture_with_bgm_events() -> Fixture {
    fixture(scenario(vec![
        event(
            "boss",
            PveTriggerType::FrameNumGte,
            10,
            None,
            &["here I come"],
            vec![bgm(Some("boss_battle"))],
        ),
        event(
            "again",
            PveTriggerType::FrameNumGte,
            20,
            None,
            &[],
            vec![bgm(Some("boss_battle"))],
        ),
        event(
            "calm",
            PveTriggerType::FrameNumGte,
            30,
            None,
            &[],
            vec![bgm(None)],
        ),
    ]))
}

#[test]
fn play_bgm_action_pushes_the_bgm_state_to_both_users_only_when_the_value_changes() {
    let mut f = fixture_with_bgm_events();

    for frame in [10, 20, 30] {
        f.update_at(frame);
    }

    for user_id in [1, 2] {
        // "again" sets the same key, so it is not a change and sends nothing.
        let states = f.sink.states_to(user_id);
        assert_eq!(
            states,
            vec![
                PveStateDto::new("bgm", Some("boss_battle"), 1),
                PveStateDto::new("bgm", None, 2),
            ]
        );
        assert_eq!(states[0].r#type, "pveState");
    }
    // The dialogue seq is a separate counter and is unaffected by state changes.
    assert_eq!(
        f.sink
            .events_to(1)
            .iter()
            .map(|e| e.seq)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn pve_sync_carries_the_current_bgm_long_after_the_event_left_the_replay_window() {
    let mut f = fixture_with_bgm_events();
    f.update_at(10);
    f.sink.clear();

    let window = REPLAY_SECONDS * f.context.get_tick_rate();
    f.context.set_frame_num(10 + window + 1);
    f.system.send_recent_events_to(&f.context, 7, 0);
    f.system.send_states_to(&f.context, 7);

    // The dialogue of that event is too old to replay; the bgm state is not.
    let sent = f.sink.sent.borrow().clone();
    assert_eq!(
        sent,
        vec![(
            7,
            Sent::State(PveStateDto::new("bgm", Some("boss_battle"), 1))
        )]
    );
}

#[test]
fn pve_sync_sends_no_state_before_any_channel_is_set() {
    let f = fixture_with_bgm_events();

    f.system.send_states_to(&f.context, 7);

    assert_eq!(f.sink.len(), 0);
}

// ---- shields (the engine half of PveShieldTest) ----

fn shield(installer_id: &str, source: &str) -> PveShield {
    PveShield {
        installer_id: installer_id.to_owned(),
        source_installer_id: source.to_owned(),
    }
}

fn shielded_fixture(shields: Vec<PveShield>) -> Fixture {
    let mut shielded = scenario(vec![]);
    shielded.shields = shields;
    fixture(shielded)
}

#[test]
fn a_shielded_installer_gets_the_component_once_and_the_shield_follows_its_sources() {
    let mut f = shielded_fixture(vec![shield("boss", "pylon_a"), shield("boss", "pylon_b")]);
    let boss = f.install("boss", PrefabType::PveNatureSlimeNest, None);

    f.update_at(0);
    f.update_at(1);
    assert_eq!(f.components.shields.borrow().len(), 1);
    let (target, shield_up) = f.components.shields.borrow()[0].clone();
    assert!(Rc::ptr_eq(&target, &boss));

    // No source installed yet: a source that was never installed does not count.
    assert!(!shield_up());

    // A late-installed source raises the shield, a destroyed one drops it.
    let pylon_a = f.install("pylon_a", PrefabType::ZapMouse, None);
    let pylon_b = f.install("pylon_b", PrefabType::ZapMouse, None);
    assert!(shield_up());
    pylon_a.destroy();
    assert!(shield_up());
    pylon_b.destroy();
    assert!(!shield_up());
}

#[test]
fn a_shielded_installer_installed_late_is_picked_up_on_a_later_frame() {
    let mut f = shielded_fixture(vec![shield("boss", "pylon")]);
    f.update_at(0);
    assert!(f.components.shields.borrow().is_empty());

    f.install("boss", PrefabType::PveNatureSlimeNest, None);
    f.update_at(1);
    assert_eq!(f.components.shields.borrow().len(), 1);
}

#[test]
fn a_destroyed_shielded_installer_gets_no_component() {
    let mut f = shielded_fixture(vec![shield("boss", "pylon")]);
    let boss = f.install("boss", PrefabType::PveNatureSlimeNest, None);
    boss.destroy();
    f.update_at(0);
    assert!(f.components.shields.borrow().is_empty());
}

#[test]
fn a_boss_that_reached_its_end_state_no_longer_counts_as_a_source() {
    let mut f = shielded_fixture(vec![shield("boss", "mini")]);
    f.install("boss", PrefabType::ZapMouse, None);
    let mini = f.install("mini", PrefabType::PveNatureSlimeNest, None);
    f.update_at(0);
    let shield_up = f.components.shields.borrow()[0].1.clone();
    assert!(shield_up());
    damage(&mini, 1000);
    assert!(!shield_up());
}

// ---- PveScenarioInstallerTest ----

#[test]
fn install_one_registers_the_object_under_its_installer_id() {
    let f = fixture(scenario(vec![]));
    let created = f.install("boss", PrefabType::ZapMouse, None);
    assert_eq!(
        f.installer
            .get_runtime()
            .unwrap()
            .get_installed_object_id(Some("boss")),
        created.get_id()
    );
}

#[test]
fn install_leaves_hp_untouched_when_max_hp_is_none() {
    let f = fixture(scenario(vec![]));
    let created = f.install("boss", PrefabType::ZapMouse, None);
    let mob = mob_of(&created);
    assert_eq!(mob.get_max_hp(), 100);
    assert_eq!(mob.get_hp(), 100);
}

#[test]
fn install_overrides_max_hp_and_current_hp_when_given() {
    let f = fixture(scenario(vec![]));
    let created = f.install("boss", PrefabType::ZapMouse, Some(500));
    let mob = mob_of(&created);
    assert_eq!(mob.get_max_hp(), 500);
    assert_eq!(mob.get_hp(), 500);
}

#[test]
fn install_installs_every_installer_in_the_list() {
    let context = new_context();
    let installer = PveScenarioInstaller::new();
    let specs: Vec<_> = ["a", "b"]
        .into_iter()
        .map(|id| PveInstallObject {
            installer_id: id.to_owned(),
            prefab_type: PrefabType::ZapMouse,
            master: Master::RightPlayer,
            position: Vector3::ZERO,
            max_hp: None,
        })
        .collect();
    installer.install(&specs, &context);

    let runtime = installer.get_runtime().unwrap();
    assert_ne!(runtime.get_installed_object_id(Some("a")), -1);
    assert_ne!(runtime.get_installed_object_id(Some("b")), -1);
    assert_eq!(runtime.get_installed_object_id(Some("unknown")), -1);
    assert_eq!(runtime.get_installed_object_id(None), -1);
}

#[test]
fn get_installed_object_is_none_when_never_installed_or_blank() {
    let f = fixture(scenario(vec![]));
    assert!(
        f.installer
            .get_installed_object(&f.context, Some("boss"))
            .is_none()
    );
    assert!(
        f.installer
            .get_installed_object(&f.context, Some("  "))
            .is_none()
    );
    assert!(f.installer.get_installed_object(&f.context, None).is_none());
}

#[test]
fn a_scenario_structure_never_expires_on_its_own() {
    let f = fixture(scenario(vec![]));
    let created = f.install("lifetime", PrefabType::FireSlime, None);
    created.flush_components();
    assert!(created.get_component::<TestLifetime>().is_none());
}

// ---- PveResultCheckerTest ----

struct CheckerFixture {
    context: Rc<GameContext>,
    checker: PveResultChecker,
    runtime: Rc<RuntimeState>,
}

fn checker_fixture() -> CheckerFixture {
    let checker = PveResultChecker::new();
    let runtime = Rc::new(RuntimeState::new());
    checker.set_runtime(Some(runtime.clone()));
    CheckerFixture {
        context: new_context(),
        checker,
        runtime,
    }
}

impl CheckerFixture {
    fn boss(&self) -> GameObjectRef {
        GameObject::new(
            Master::RightPlayer,
            PrefabType::ZapMouse,
            Vector3::ZERO,
            &self.context,
        )
    }

    fn registered_boss(&self, installer_id: &str) -> GameObjectRef {
        let boss = self.boss();
        self.runtime.register(installer_id, &boss);
        boss
    }
}

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn left_player_death_fails_regardless_of_objectives() {
    let f = checker_fixture();
    f.checker.set_objective_installer_ids(&ids(&["boss"]));
    f.checker.set_loser(Master::LeftPlayer);

    assert!(f.checker.check_result(&f.context));
    assert_eq!(f.checker.get_loser(), Some(Master::LeftPlayer));
}

#[test]
fn destroy_objectives_clears_once_every_objective_is_terminal() {
    let f = checker_fixture();
    let boss = f.registered_boss("boss");
    f.checker.set_objective_installer_ids(&ids(&["boss"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));

    assert!(!f.checker.check_result(&f.context));

    boss.destroy();

    assert!(f.checker.check_result(&f.context));
    assert_eq!(f.checker.get_loser(), Some(Master::RightPlayer));
}

#[test]
fn an_objective_never_installed_blocks_the_win() {
    let f = checker_fixture();
    let boss = f.registered_boss("boss");
    boss.destroy();

    // "extra" is a second objective that no InstallObject action has installed yet.
    f.checker
        .set_objective_installer_ids(&ids(&["boss", "extra"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));

    assert!(!f.checker.check_result(&f.context));

    // Once it is installed and destroyed too, the win goes through.
    let extra = f.registered_boss("extra");
    extra.destroy();

    assert!(f.checker.check_result(&f.context));
}

fn survive(seconds: i32) -> PveScenarioRules {
    PveScenarioRules {
        win_condition: PveWinCondition::Survive,
        survive_seconds: Some(seconds),
    }
}

#[test]
fn survive_clears_once_the_frame_threshold_is_reached_while_an_objective_is_never_installed() {
    let f = checker_fixture();
    f.checker
        .set_objective_installer_ids(&ids(&["never-installed"]));
    f.checker.configure_rules(Some(&survive(10)));

    f.context.set_frame_num(10 * 20 - 1);
    assert!(!f.checker.check_result(&f.context));

    f.context.set_frame_num(10 * 20);
    assert!(f.checker.check_result(&f.context));
    assert_eq!(f.checker.get_loser(), Some(Master::RightPlayer));
}

#[test]
fn survive_clears_before_the_timer_once_every_objective_is_terminal() {
    let f = checker_fixture();
    let boss = f.registered_boss("boss");
    f.checker.set_objective_installer_ids(&ids(&["boss"]));
    f.checker.configure_rules(Some(&survive(90)));
    f.context.set_frame_num(5 * 20);

    assert!(!f.checker.check_result(&f.context));

    boss.destroy();

    assert!(f.checker.check_result(&f.context));
    assert_eq!(f.checker.get_loser(), Some(Master::RightPlayer));
}

#[test]
fn survive_does_not_clear_before_the_timer_while_an_objective_is_alive() {
    let f = checker_fixture();
    let boss = f.registered_boss("boss");
    f.registered_boss("structure");
    boss.destroy();

    f.checker
        .set_objective_installer_ids(&ids(&["boss", "structure"]));
    f.checker.configure_rules(Some(&survive(90)));

    f.context.set_frame_num(90 * 20 - 1);
    assert!(!f.checker.check_result(&f.context));

    f.context.set_frame_num(90 * 20);
    assert!(f.checker.check_result(&f.context));
}

#[test]
fn survive_without_objectives_clears_only_on_the_timer() {
    let f = checker_fixture();
    f.checker.set_objective_installer_ids(&[]);
    f.checker.configure_rules(Some(&survive(10)));

    f.context.set_frame_num(10 * 20 - 1);
    assert!(!f.checker.check_result(&f.context));

    f.context.set_frame_num(10 * 20);
    assert!(f.checker.check_result(&f.context));
    assert_eq!(f.checker.get_loser(), Some(Master::RightPlayer));
}

// A freshly installed object joins the world list only on the next frame. Being absent from that
// list at frame 0 must not count as destroyed; it once cleared every scenario the instant the
// match started.
#[test]
fn an_objective_not_yet_in_the_world_list_does_not_clear() {
    let f = checker_fixture();
    f.registered_boss("boss");
    f.checker.set_objective_installer_ids(&ids(&["boss"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));

    assert!(
        f.context
            .get_game_session_data()
            .game_objects_ref()
            .is_empty()
    );
    assert!(!f.checker.check_result(&f.context));
}

#[test]
fn the_first_loser_stays_the_loser() {
    let checker = PveResultChecker::new();
    checker.set_cleared();
    checker.set_failed();
    assert_eq!(checker.get_loser(), Some(Master::RightPlayer));
    assert!(checker.is_end());
}

// ---- PveObjectiveSystemTest ----

struct ObjectiveFixture {
    context: Rc<GameContext>,
    sink: Rc<RecordingSink>,
    checker: Rc<PveResultChecker>,
    runtime: Rc<RuntimeState>,
    system: PveObjectiveSystem,
}

fn objective_fixture() -> ObjectiveFixture {
    let sink = RecordingSink::new();
    let checker = Rc::new(PveResultChecker::new());
    let runtime = Rc::new(RuntimeState::new());
    checker.set_runtime(Some(runtime.clone()));
    let system = PveObjectiveSystem::new(checker.clone(), sink.clone());
    ObjectiveFixture {
        context: new_context(),
        sink,
        checker,
        runtime,
        system,
    }
}

impl ObjectiveFixture {
    fn install(&self, installer_id: &str) -> GameObjectRef {
        let boss = GameObject::new(
            Master::RightPlayer,
            PrefabType::ZapMouse,
            Vector3::ZERO,
            &self.context,
        );
        self.runtime.register(installer_id, &boss);
        boss
    }

    fn update_at(&mut self, frame_num: i32) {
        self.context.set_frame_num(frame_num);
        self.system.update(&self.context);
    }
}

#[test]
fn first_update_sends_to_both_users_with_type_field() {
    let mut f = objective_fixture();
    f.checker.set_objective_installer_ids(&ids(&["a", "b"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));
    f.install("a");

    f.update_at(0);

    assert_eq!(f.sink.objectives_to(1).len(), 1);
    assert_eq!(f.sink.objectives_to(2).len(), 1);
    let dto = &f.sink.objectives_to(1)[0];
    assert_eq!(dto.r#type, "pveObjective");
    assert_eq!(dto.win_condition, PveWinConditionDto::DestroyObjectives);
    assert_eq!(dto.survive_seconds, 0);
    assert_eq!(dto.remaining_seconds, 0);
    assert_eq!(dto.objectives_total, 2);
    // "b" is not installed yet and still counts.
    assert_eq!(dto.objectives_remaining, 2);
}

#[test]
fn does_not_resend_while_nothing_changes() {
    let mut f = objective_fixture();
    f.checker.set_objective_installer_ids(&ids(&["a"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));
    f.install("a");

    f.update_at(0);
    f.update_at(1);
    f.update_at(100);
    f.update_at(200);

    assert_eq!(f.sink.len(), 2);
}

#[test]
fn send_current_to_answers_one_user_without_disturbing_change_detection() {
    let mut f = objective_fixture();
    f.checker.set_objective_installer_ids(&ids(&["a", "b"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));
    f.install("a");
    f.update_at(0);
    f.sink.clear();

    f.context.set_frame_num(5);
    f.system.send_current_to(&f.context, 3);

    assert_eq!(f.sink.len(), 1);
    assert!(f.sink.objectives_to(1).is_empty());
    let dto = &f.sink.objectives_to(3)[0];
    assert_eq!(dto.r#type, "pveObjective");
    assert_eq!(dto.objectives_total, 2);
    assert_eq!(dto.objectives_remaining, 2);

    f.update_at(6);
    assert_eq!(f.sink.len(), 1);
}

#[test]
fn send_current_to_before_the_first_update_does_not_suppress_the_first_broadcast() {
    let mut f = objective_fixture();
    f.checker.set_objective_installer_ids(&ids(&["a"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));
    f.install("a");

    f.context.set_frame_num(0);
    f.system.send_current_to(&f.context, 1);
    f.update_at(0);

    assert_eq!(f.sink.objectives_to(1).len(), 2);
}

#[test]
fn resends_when_an_objective_is_destroyed() {
    let mut f = objective_fixture();
    f.checker.set_objective_installer_ids(&ids(&["a", "b"]));
    f.checker
        .configure_rules(Some(&PveScenarioRules::default_rules()));
    let a = f.install("a");
    f.install("b");

    f.update_at(0);
    a.destroy();
    f.update_at(1);
    f.update_at(2);

    let sent = f.sink.objectives_to(1);
    assert_eq!(
        sent.iter()
            .map(|dto| dto.objectives_remaining)
            .collect::<Vec<_>>(),
        vec![2, 1]
    );
    assert_eq!(sent[1].objectives_total, 2);
}

#[test]
fn survive_counts_down_rounding_up_and_resends_once_per_second() {
    let mut f = objective_fixture();
    f.checker.configure_rules(Some(&survive(10)));

    for frame in [0, 1, 19, 20, 199, 200, 250] {
        f.update_at(frame);
    }

    let sent = f.sink.objectives_to(1);
    assert_eq!(
        sent.iter()
            .map(|dto| dto.remaining_seconds)
            .collect::<Vec<_>>(),
        vec![10, 9, 1, 0]
    );
    for dto in &sent {
        assert_eq!(dto.win_condition, PveWinConditionDto::Survive);
        assert_eq!(dto.survive_seconds, 10);
        assert_eq!(dto.objectives_total, 0);
        assert_eq!(dto.objectives_remaining, 0);
    }
}

// ---- PveLoopTest, through PveMatch ----

struct Scenarios;

impl PveScenarioSource for Scenarios {
    fn find_by_id(&self, scenario_id: i64) -> Result<Option<PveScenario>, PveScenarioSourceError> {
        if scenario_id != DEFAULT_SCENARIO_ID && scenario_id != 5 {
            return Ok(None);
        }
        let installer = |id: &str| PveInstallObject {
            installer_id: id.to_owned(),
            prefab_type: PrefabType::ZapMouse,
            master: Master::RightPlayer,
            position: Vector3::ZERO,
            max_hp: None,
        };
        Ok(Some(PveScenario {
            objective_installer_ids: ids(&["boss"]),
            installers: vec![installer("boss")],
            events: vec![event(
                "intro",
                PveTriggerType::FrameNumGte,
                0,
                None,
                &["hello"],
                vec![],
            )],
            rules: if scenario_id == 5 {
                survive(30)
            } else {
                PveScenarioRules::default_rules()
            },
            shields: vec![],
        }))
    }
}

fn pve_match(scenario_id: Option<i64>) -> (Rc<GameContext>, Rc<RecordingSink>, PveMatch) {
    let context = new_context();
    let sink = RecordingSink::new();
    let pve = PveMatch::setup(
        &PveScenarioRegistry::new(Arc::new(Scenarios)),
        scenario_id,
        &context,
        sink.clone(),
        Rc::new(TestComponents::default()),
    )
    .unwrap();
    (context, sink, pve)
}

#[test]
fn send_pve_state_to_sends_the_objective_then_the_missed_events_to_the_asking_user() {
    let (context, sink, mut pve) = pve_match(None);
    pve.before_result_check(&context, SessionType::PVE);
    sink.clear();

    pve.send_pve_state_to(&context, 7, 0);

    let sent = sink.sent.borrow().clone();
    assert_eq!(sent.len(), 2);
    assert!(matches!(&sent[0], (7, Sent::Objective(dto)) if dto.objectives_total == 1));
    assert!(matches!(&sent[1], (7, Sent::Script(dto)) if dto.seq == 1));

    sink.clear();
    pve.send_pve_state_to(&context, 7, 1);
    assert_eq!(sink.len(), 1);
}

#[test]
fn before_result_check_runs_only_for_pve_sessions() {
    let (context, sink, mut pve) = pve_match(None);

    pve.before_result_check(&context, SessionType::PVP);
    assert_eq!(sink.len(), 0);

    pve.before_result_check(&context, SessionType::PVE);
    assert_eq!(sink.objectives_to(1).len(), 1);
    assert_eq!(sink.events_to(2).len(), 1);
}

#[test]
fn setup_uses_the_session_scenario_and_rules_and_clears_when_the_boss_dies() {
    let (context, _sink, pve) = pve_match(Some(5));
    assert_eq!(
        pve.result_checker().get_win_condition(),
        PveWinCondition::Survive
    );
    assert_eq!(pve.result_checker().get_survive_seconds(), 30);

    let (context_default, _sink, pve_default) = pve_match(None);
    assert_eq!(
        pve_default.result_checker().get_win_condition(),
        PveWinCondition::DestroyObjectives
    );
    assert!(!pve_default.result_checker().check_result(&context_default));
    pve_default
        .installer()
        .get_installed_object(&context_default, Some("boss"))
        .unwrap()
        .destroy();
    assert!(pve_default.result_checker().check_result(&context_default));
    let _ = context;
}

#[test]
fn setup_with_an_unknown_scenario_fails_with_the_java_message() {
    let context = new_context();
    let error = PveMatch::setup(
        &PveScenarioRegistry::new(Arc::new(Scenarios)),
        Some(99),
        &context,
        RecordingSink::new(),
        Rc::new(TestComponents::default()),
    )
    .err()
    .unwrap();
    assert_eq!(error.to_string(), "Unknown scenarioId: 99");
}

#[test]
fn game_end_helpers_match_handle_game_end() {
    assert!(!PveMatch::has_time_limit());
    let mmr = PveMatch::game_end_mmr();
    assert_eq!(
        (
            mmr.last_left_mmr,
            mmr.last_right_mmr,
            mmr.new_left_mmr,
            mmr.new_right_mmr
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(PveMatch::users_to_mark_online(4, -1), vec![4]);
    assert_eq!(PveMatch::users_to_mark_online(4, 9), vec![4, 9]);
    assert!(PveMatch::users_to_mark_online(-1, -1).is_empty());
}
