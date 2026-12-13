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
use ac_sim::game::domain::object::component::mob::simple::healing_totem::HealingTotem;
use ac_sim::game::domain::object::component::mob::simple::mana_well_mob::ManaWellMob;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::AsPveBossMob;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::vine_witch_mob::{
    VineFan, VineWitchMob,
};
use ac_sim::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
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
fn a_totem_heals_only_injured_allied_units() {
    use ac_sim::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
    use ac_sim::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
    let context = GameContext::for_test();
    context.set_delta_time(1.0);
    let totem_object = object(
        &context,
        Master::LeftPlayer,
        PrefabType::HealingTotem,
        Vector3::ZERO,
    );
    use ac_sim::game::domain::parameter::GameObjectKey;
    use ac_sim::game::domain::parameters::{MapParameterSource, Parameters};
    let source = MapParameterSource::new()
        .with("healing_totem", "hp", 10.0)
        .with("healing_totem", "damage", -3.0)
        .with("healing_totem", "attack_interval", 1.0)
        .with("healing_totem", "effect_radius", 5.0);
    let params = Parameters::new(std::sync::Arc::new(source));
    HealingTotem::install(&totem_object, params.object(GameObjectKey::HealingTotem));
    let totem = totem_object.get_component::<HealingTotem>().unwrap();
    let player = object(
        &context,
        Master::LeftPlayer,
        PrefabType::Player,
        Vector3::ZERO,
    );
    let health = PlayerHealthComponent::new(&player, 100);
    player.add_component_immediately(health.clone());
    health.mob_base().set_hp(1);
    totem.mob_base().set_hp(1);
    let ally = object(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::new(1.0, 0.0, 0.0),
    );
    let ally_mob = Slime::new(&ally, 20, 1.0, 1, 10, 1.0);
    ally.add_component_immediately(ally_mob.clone());
    let enemy = object(
        &context,
        Master::RightPlayer,
        PrefabType::ZapMouse,
        Vector3::new(1.0, 0.0, 0.0),
    );
    let enemy_mob = Slime::new(&enemy, 20, 1.0, 1, 10, 1.0);
    enemy.add_component_immediately(enemy_mob.clone());
    ally_mob.apply_damage(AttackInfo::new(10, ElementType::None));
    enemy_mob.apply_damage(AttackInfo::new(10, ElementType::None));

    totem.update();

    assert_eq!(health.get_hp(), 1);
    assert_eq!(totem.get_hp(), 1);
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

    witch.on_damaged(AttackInfo::new(40, ElementType::None));
    assert_eq!(witch.get_hp(), 60);
    witch.update();
    assert_eq!(fan.count.get(), 0, "above half hp");

    witch.on_damaged(AttackInfo::new(10, ElementType::None));
    assert_eq!(witch.get_hp(), 50);
    witch.update();
    // the timer starts at one interval, so the first fan goes out on the next update
    assert_eq!(fan.count.get(), 1);
    assert_eq!(
        fan.casts.borrow()[0],
        (Vector3::ZERO, Vector3::new(2.0, 0.0, 0.0))
    );
    // while fans remain, the behavior reports a cast without casting a magic
    assert!(witch.cast_magic_virtual(&victim));
}
