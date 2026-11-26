//! Smoke tests for the simple mobs, the self attackers, `VineWitchMob` and
//! `PveScenarioComponentsImpl::remove_lifetime_components`. Java has no tests for these classes;
//! each test pins one rule of the Java source.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::Component;
use ac_sim::game::domain::object::component::damageable::Damageable;
use ac_sim::game::domain::object::component::mob::component::self_healer::SelfHealer;
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::component::mob::pve_scenario_components_impl::{
    PveScenarioComponentsImpl, SpawnerFactory,
};
use ac_sim::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use ac_sim::game::domain::object::component::mob::simple::mana_well_mob::ManaWellMob;
use ac_sim::game::domain::object::component::mob::simple::totem::Totem;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::{
    AsPveBossMob, BossMagic,
};
use ac_sim::game::domain::object::component::mob::statemachine::attacker::vine_witch_mob::{
    VineFan, VineWitchMob,
};
use ac_sim::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::frame::game_event_dto::GameEventDto;
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::pve::pve_scenario_components::PveScenarioComponents;

fn object(
    context: &GameContext,
    master: Master,
    prefab_type: PrefabType,
    position: Vector3,
) -> GameObjectRef {
    let game_object = GameObject::new_detached(master, prefab_type, position, context);
    game_object.set_status(Status::Idle);
    context
        .get_game_session_data()
        .push_game_object(game_object.clone());
    game_object
}

#[test]
fn a_totem_applies_its_damage_to_allies_in_range_once_per_interval() {
    let context = GameContext::for_test();
    context.set_delta_time(1.0);
    let totem_object = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    let totem = Totem::new(&totem_object, 10, -3, 1.0, 5.0, 3);
    let ally = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::new(1.0, 0.0, 0.0),
    );
    let ally_mob = DummyMob::new(&ally, 20);
    ally.add_component_immediately(ally_mob.clone());
    let enemy = object(
        &context,
        Master::RightPlayer,
        PrefabType::ZapMouse,
        Vector3::new(1.0, 0.0, 0.0),
    );
    let enemy_mob = DummyMob::new(&enemy, 20);
    enemy.add_component_immediately(enemy_mob.clone());
    ally_mob.apply_damage(AttackInfo::new(10, ElementType::None));
    enemy_mob.apply_damage(AttackInfo::new(10, ElementType::None));

    totem.update();

    assert_eq!(ally_mob.get_hp(), 13);
    assert_eq!(enemy_mob.get_hp(), 10);
    assert_eq!(totem_object.get_status(), Status::Attack);
}

#[test]
fn a_self_healer_heals_its_own_mob_when_the_interval_has_passed() {
    let context = GameContext::for_test();
    context.set_delta_time(0.6);
    let owner = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    let mob = DummyMob::new(&owner, 20);
    owner.add_component_immediately(mob.clone());
    mob.apply_damage(AttackInfo::new(10, ElementType::None));
    let healer = SelfHealer::new(&owner, 4, 1.0, ElementType::Nature);
    owner.add_component_immediately(healer.clone());
    healer.start();

    healer.update();
    assert_eq!(mob.get_hp(), 10);
    healer.update();
    assert_eq!(mob.get_hp(), 14);
}

#[test]
fn a_mana_well_starts_and_stops_for_a_player_side() {
    let context = GameContext::for_test();
    let owner = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    let well = ManaWellMob::new(&owner, 10);

    // Java panics for a master without player data; a player side works both ways.
    well.start();
    well.on_destroy();
}

struct NoSpawners;

impl SpawnerFactory for NoSpawners {
    fn remove_spawner(&self, _game_object: &GameObjectRef) {}

    fn add_spawner(&self, _: &GameObjectRef, _: Option<PrefabType>, _: f32, _: i32) {}
}

#[test]
fn remove_lifetime_components_removes_the_timed_self_destroyer_at_the_next_flush() {
    let context = GameContext::for_test();
    let owner = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    owner.add_component_immediately(TimedSelfDestroyer::new(&owner, 5.0));
    owner.add_component_immediately(DummyMob::new(&owner, 20));
    let components = PveScenarioComponentsImpl::new(Rc::new(NoSpawners));

    components.remove_lifetime_components(&owner);
    owner.flush_components();

    assert!(!owner.has_component::<TimedSelfDestroyer>());
    assert!(owner.has_component::<DummyMob>());
}

#[derive(Default)]
struct RecordingFan {
    casts: RefCell<Vec<(Vector3, Vector3)>>,
    count: Cell<i32>,
}

impl VineFan for RecordingFan {
    fn run(&self, _: &GameContext, _: Master, cast_origin: Vector3, target_position: Vector3) {
        self.casts.borrow_mut().push((cast_origin, target_position));
        self.count.set(self.count.get() + 1);
    }
}

#[test]
fn a_vine_witch_starts_its_rage_fans_when_it_drops_to_half_hp() {
    let context = GameContext::for_test();
    context.set_delta_time(0.05);
    let witch_object = object(
        &context,
        Master::RightPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    let fan = Rc::new(RecordingFan::default());
    let witch = VineWitchMob::new(
        &witch_object,
        100,
        1.0,
        3,
        1.0,
        5.0,
        vec![],
        Some(fan.clone()),
    );
    let victim = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::new(2.0, 0.0, 0.0),
    );
    victim.add_component_immediately(DummyMob::new(&victim, 50));

    witch.update();
    assert_eq!(fan.count.get(), 0, "no fan before the rage pattern");
    assert!(context.drain_events::<GameEventDto>().is_empty());

    witch.on_damaged(AttackInfo::new(40, ElementType::None));
    assert_eq!(witch.get_hp(), 60);
    witch.update();
    assert_eq!(fan.count.get(), 0, "above half hp");
    assert!(context.drain_events::<GameEventDto>().is_empty());

    witch.on_damaged(AttackInfo::new(10, ElementType::None));
    assert_eq!(witch.get_hp(), 50);
    witch.update();
    // the timer starts at one interval, so the first fan goes out on the next update
    assert_eq!(fan.count.get(), 1);
    assert_eq!(
        fan.casts.borrow()[0],
        (Vector3::ZERO, Vector3::new(2.0, 0.0, 0.0))
    );
    let event = GameEventDto {
        r#type: "vineWitchFan".into(),
        actor_id: witch_object.get_id(),
        target_id: victim.get_id(),
    };
    assert_eq!(
        context.drain_events::<GameEventDto>().as_slice(),
        std::slice::from_ref(&event)
    );

    // while fans remain, the behavior reports a cast without casting a magic
    assert!(witch.cast_magic_virtual(&victim));
    assert!(context.drain_events::<GameEventDto>().is_empty());

    let in_range = victim.get_position();
    victim.set_position_in_place(Vector3::new(12.0, 0.0, 0.0));
    for _ in 0..10 {
        witch.update();
    }
    assert_eq!(fan.count.get(), 1);
    assert!(context.drain_events::<GameEventDto>().is_empty());

    victim.set_position_in_place(in_range);
    for _ in 0..30 {
        witch.update();
    }
    assert_eq!(fan.count.get(), 4);
    assert_eq!(
        context.drain_events::<GameEventDto>(),
        [event.clone(), event.clone(), event]
    );
}

#[test]
fn a_vine_witch_does_not_announce_a_fan_aimed_at_its_own_position() {
    let context = GameContext::for_test();
    context.set_delta_time(0.05);
    let witch_object = object(
        &context,
        Master::RightPlayer,
        PrefabType::PveVineWitch,
        Vector3::ZERO,
    );
    let fan = Rc::new(RecordingFan::default());
    let witch = VineWitchMob::new(
        &witch_object,
        100,
        0.0,
        3,
        8.0,
        7.0,
        vec![],
        Some(fan.clone()),
    );
    let victim = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    victim.add_component_immediately(DummyMob::new(&victim, 100));

    witch.on_damaged(AttackInfo::new(50, ElementType::None));
    witch.update();

    assert_eq!(fan.count.get(), 1);
    assert!(context.drain_events::<GameEventDto>().is_empty());
}

struct AcceptedBossMagic {
    id: i64,
    is_spawn: bool,
    targets: RefCell<Vec<Vector3>>,
}

impl BossMagic for AcceptedBossMagic {
    fn get_id(&self) -> i64 {
        self.id
    }

    fn is_spawn(&self) -> bool {
        self.is_spawn
    }

    fn cast(&self, _: &GameContext, _: Master, target: Vector3, _: Vector3) -> bool {
        self.targets.borrow_mut().push(target);
        true
    }
}

#[test]
fn a_vine_witch_announces_each_accepted_boss_magic_to_its_combat_target() {
    let context = GameContext::for_test();
    let witch_object = object(
        &context,
        Master::RightPlayer,
        PrefabType::PveVineWitch,
        Vector3::ZERO,
    );
    let victim = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::new(2.0, 0.0, 0.0),
    );
    let toss = Rc::new(AcceptedBossMagic {
        id: 1,
        is_spawn: false,
        targets: RefCell::default(),
    });
    let colony = Rc::new(AcceptedBossMagic {
        id: 2,
        is_spawn: true,
        targets: RefCell::default(),
    });
    let witch = VineWitchMob::new(
        &witch_object,
        100,
        0.0,
        3,
        8.0,
        7.0,
        vec![toss.clone(), colony.clone()],
        None,
    );
    let event = GameEventDto {
        r#type: "vineWitchCast".into(),
        actor_id: witch_object.get_id(),
        target_id: victim.get_id(),
    };

    assert!(witch.cast_magic_virtual(&victim));
    assert_eq!(
        context.drain_events::<GameEventDto>().as_slice(),
        std::slice::from_ref(&event)
    );
    assert_eq!(*toss.targets.borrow(), [victim.get_position()]);
    assert!(colony.targets.borrow().is_empty());

    assert!(witch.cast_magic_virtual(&victim));
    assert_eq!(context.drain_events::<GameEventDto>(), [event]);
    assert_eq!(*colony.targets.borrow(), [witch_object.get_position()]);

    assert!(!witch.cast_magic_virtual(&victim));
    assert!(context.drain_events::<GameEventDto>().is_empty());
}
