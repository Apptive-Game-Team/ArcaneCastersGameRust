//! Ports of `MobCombatDeathTest`, `MobOverrideMaxHpTest`, `MobHitEventTest`, `DeathFieldTest` and
//! `AerialDeathFallTest`. They exercise `Mob`, `DeathField` and `AerialDeathFall`.
//!
//! Java mocks `GameContext`; here a real test context stands in. An object built with
//! `GameObject::new_detached` is what a mocked context gives (not queued, not started), and the
//! objects a death spawns land in the context's `game_objects_to_add` list, where
//! `verify(gameContext).createGameObject(..)` becomes a look at that list.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use ac_sim::component_interfaces;
use ac_sim::game::config::game_config;
use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::combat_death_listener::CombatDeathListener;
use ac_sim::game::domain::object::component::damageable::Damageable;
use ac_sim::game::domain::object::component::mob::detector::target_relation;
use ac_sim::game::domain::object::component::mob::mob::{Mob, MobBase};
use ac_sim::game::domain::object::component::physic::z_physics::ZPhysics;
use ac_sim::game::domain::object::component::{Component, ComponentBase};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::frame::game_event_dto::GameEventDto;
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::{GameContext, GameObjectObserver};
use ac_sim::game::util::random::JavaRandom;

// ---- fixtures ----

/// The test-local `Mob` subclass of the Java tests: `onDeath` destroys the object.
struct TestMob {
    mob: MobBase,
    falls_on_death: bool,
}

impl TestMob {
    fn new(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Self::with_fall(game_object, max_hp, true)
    }

    /// `PointDeathMob`, which stands in for `SelfDestructMob`: its death happens at a point, so
    /// it must not drift down first.
    fn point_death(game_object: &GameObject, max_hp: i32) -> Rc<Self> {
        Self::with_fall(game_object, max_hp, false)
    }

    fn with_fall(game_object: &GameObject, max_hp: i32, falls_on_death: bool) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 1.0),
            falls_on_death,
        })
    }
}

impl Mob for TestMob {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }

    fn falls_on_death(&self) -> bool {
        self.falls_on_death
    }
}

impl Component for TestMob {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn update(&self) {
        self.mob.update();
    }

    component_interfaces!(Mob, Damageable);
}

ac_sim::impl_mob_damageable!(TestMob);

struct RecordingCombatDeathListener {
    base: ComponentBase,
    notifications: Cell<i32>,
}

impl RecordingCombatDeathListener {
    fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            notifications: Cell::new(0),
        })
    }
}

impl CombatDeathListener for RecordingCombatDeathListener {
    fn on_combat_death(&self) {
        self.notifications.set(self.notifications.get() + 1);
    }
}

impl Component for RecordingCombatDeathListener {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(CombatDeathListener);
}

struct CountingComponent {
    base: ComponentBase,
    updates: Cell<i32>,
}

impl Component for CountingComponent {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        self.updates.set(self.updates.get() + 1);
    }
}

fn object(
    context: &GameContext,
    master: Master,
    prefab_type: PrefabType,
    position: Vector3,
) -> GameObjectRef {
    let game_object = GameObject::new_detached(master, prefab_type, position, context);
    game_object.set_status(Status::Idle);
    game_object
}

fn listener(game_object: &GameObjectRef) -> Rc<RecordingCombatDeathListener> {
    let listener = RecordingCombatDeathListener::new(game_object);
    game_object.add_component(listener.clone());
    game_object.flush_components();
    listener
}

fn add(game_object: &GameObjectRef, mob: Rc<TestMob>) -> Rc<TestMob> {
    game_object.add_component(mob.clone());
    game_object.flush_components();
    mob
}

fn hit(damage: i32) -> AttackInfo {
    AttackInfo::new(damage, ElementType::None)
}

// ---- MobCombatDeathTest ----

fn combat_owner(context: &GameContext) -> GameObjectRef {
    let owner = object(
        context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    owner.set_element(ElementType::Lightning);
    owner
}

#[test]
fn notifies_combat_death_listener_only_when_damage_is_lethal() {
    let context = GameContext::for_test();
    let owner = combat_owner(&context);
    let listener = listener(&owner);
    let mob = TestMob::new(&owner, 10);

    mob.apply_damage(hit(9));
    assert_eq!(listener.notifications.get(), 0);

    mob.apply_damage(hit(1));
    assert_eq!(listener.notifications.get(), 1);
}

#[test]
fn direct_destroy_does_not_notify_combat_death_listener() {
    let context = GameContext::for_test();
    let owner = combat_owner(&context);
    let listener = listener(&owner);

    owner.destroy();

    assert_eq!(listener.notifications.get(), 0);
}

// ---- MobOverrideMaxHpTest ----

#[derive(Default)]
struct UpdateCounter {
    updated_ids: RefCell<Vec<i32>>,
}

impl GameObjectObserver for UpdateCounter {
    fn create_game_object(&self, _game_object: &GameObjectRef) {}

    fn update_game_object(&self, game_object: &GameObjectRef) {
        self.updated_ids.borrow_mut().push(game_object.get_id());
    }
}

#[test]
fn overrides_both_max_hp_and_current_hp_and_tells_the_client() {
    let context = GameContext::for_test();
    let observer = Rc::new(UpdateCounter::default());
    context.set_observer(Some(observer.clone()));
    let game_object = object(
        &context,
        Master::RightPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    let mob = add(&game_object, TestMob::new(&game_object, 100));
    observer.updated_ids.borrow_mut().clear();

    mob.override_max_hp(500);

    assert_eq!(mob.get_max_hp(), 500);
    assert_eq!(mob.get_hp(), 500);
    // applyUpdate() queues the new gauge so the client learns the overridden hp this frame,
    // rather than only after the next damage event.
    assert_eq!(*observer.updated_ids.borrow(), vec![game_object.get_id()]);
}

#[test]
fn a_non_positive_override_is_ignored() {
    let context = GameContext::for_test();
    let game_object = object(
        &context,
        Master::RightPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    let mob = add(&game_object, TestMob::new(&game_object, 100));

    mob.override_max_hp(0);
    mob.override_max_hp(-10);

    assert_eq!(mob.get_max_hp(), 100);
    assert_eq!(mob.get_hp(), 100);
}

// ---- MobHitEventTest ----

fn plain_object(context: &GameContext, master: Master) -> GameObjectRef {
    let game_object = object(context, master, PrefabType::ZapMouse, Vector3::ZERO);
    game_object.set_element(ElementType::None);
    game_object
}

#[test]
fn publishes_hit_event_when_damage_lands() {
    let context = GameContext::for_test();
    // A test context hands out ids from 0, and an attacker id of 0 means "no attacker", so burn
    // id 0 first (Java's ids come from a counter that is already past 0).
    plain_object(&context, Master::LeftPlayer);
    let attacker = plain_object(&context, Master::LeftPlayer);
    let target = plain_object(&context, Master::RightPlayer);
    let mob = TestMob::new(&target, 10);

    mob.apply_damage(hit(3).with_attacker(&attacker));

    assert_eq!(
        context.drain_events::<GameEventDto>(),
        vec![GameEventDto::hit(attacker.get_id(), target.get_id())]
    );
}

#[test]
fn publishes_nothing_when_damage_has_no_attacker() {
    let context = GameContext::for_test();
    let target = plain_object(&context, Master::RightPlayer);
    let mob = TestMob::new(&target, 10);

    mob.apply_damage(hit(3));

    assert!(context.drain_events::<GameEventDto>().is_empty());
}

#[test]
fn publishes_nothing_for_heals() {
    let context = GameContext::for_test();
    // burn id 0, which means "no attacker" (see publishes_hit_event_when_damage_lands)
    plain_object(&context, Master::LeftPlayer);
    let healer = plain_object(&context, Master::LeftPlayer);
    let target = plain_object(&context, Master::LeftPlayer);
    let mob = TestMob::new(&target, 10);

    mob.apply_damage(hit(-3).with_attacker(&healer));

    assert!(context.drain_events::<GameEventDto>().is_empty());
}

// ---- DeathFieldTest ----

fn field_owner(
    context: &GameContext,
    position: Vector3,
    elements: &[ElementType],
) -> GameObjectRef {
    let owner = object(context, Master::LeftPlayer, PrefabType::ZapMouse, position);
    owner.set_elements(elements.iter().copied());
    owner
}

fn created(context: &GameContext) -> Vec<GameObjectRef> {
    context
        .get_game_session_data()
        .game_objects_to_add_snapshot()
}

#[test]
fn combat_death_lays_the_element_field_on_the_ground_for_the_owner() {
    let context = GameContext::for_test();
    let owner = field_owner(&context, Vector3::new(2.0, 3.0, 4.0), &[ElementType::Fire]);
    let mob = TestMob::new(&owner, 5);

    mob.apply_damage(hit(5));

    let created = created(&context);
    let field = created.last().expect("a field is laid");
    assert_eq!(field.get_type(), PrefabType::FireField);
    assert_eq!(field.get_master(), Master::LeftPlayer);
    assert_eq!(field.get_position(), Vector3::new(2.0, 0.0, 4.0));
}

#[test]
fn picks_one_of_the_field_elements_when_the_body_has_several() {
    // RepeatedTest(20): a different seed per repetition.
    for seed in 0..20 {
        let context = GameContext::for_test();
        context.set_rng(Box::new(JavaRandom::new(seed)));
        let owner = field_owner(
            &context,
            Vector3::ZERO,
            &[
                ElementType::Water,
                ElementType::Wind,
                ElementType::Lightning,
            ],
        );
        let mob = TestMob::new(&owner, 1);

        mob.apply_damage(hit(1));

        // exactly one field
        let created = created(&context);
        assert_eq!(created.len(), 1);
        assert!(
            [PrefabType::WaterField, PrefabType::ElectricField].contains(&created[0].get_type())
        );
    }
}

#[test]
fn elements_without_a_field_leave_nothing() {
    let context = GameContext::for_test();
    let owner = field_owner(
        &context,
        Vector3::ZERO,
        &[ElementType::Rock, ElementType::Wind],
    );
    let mob = TestMob::new(&owner, 1);

    mob.apply_damage(hit(1));

    assert!(created(&context).is_empty());
}

#[test]
fn direct_destroy_leaves_nothing() {
    let context = GameContext::for_test();
    let owner = field_owner(&context, Vector3::ZERO, &[ElementType::Fire]);
    let _mob = TestMob::new(&owner, 1);

    owner.destroy();

    assert!(created(&context).is_empty());
}

// ---- AerialDeathFallTest ----

const MAX_TICKS: i32 = 200;

fn aerial_context() -> Rc<GameContext> {
    let context = GameContext::for_test();
    context.set_delta_time(0.05);
    context
}

fn aerial_object(context: &GameContext, height: f32) -> GameObjectRef {
    let game_object = aerial_body(
        context,
        Master::LeftPlayer,
        PrefabType::ThunderSpirit,
        Vector3::new(9.0, height, 5.0),
    );
    game_object.add_component(ZPhysics::with_hover(&game_object, height));
    game_object.flush_components();
    game_object
}

fn aerial_body(
    context: &GameContext,
    master: Master,
    prefab_type: PrefabType,
    position: Vector3,
) -> GameObjectRef {
    let game_object = object(context, master, prefab_type, position);
    game_object.set_element(ElementType::Lightning);
    game_object
}

// mimics the tick order of ComponentUpdateSystem, PhysicSystem and GameObjectAddRemoteSystem
fn tick(game_object: &GameObjectRef, z_physics: &ZPhysics) {
    game_object.update();
    if !game_object.is_active() {
        return;
    }
    if z_physics.can_hover() {
        z_physics.apply_hover();
    } else {
        z_physics.apply_z_force();
    }
    game_object.flush_components();
}

fn simulate_until_destroyed(game_object: &GameObjectRef, z_physics: &ZPhysics) -> i32 {
    let mut ticks = 0;
    while !game_object.is_destroyed() && ticks < MAX_TICKS {
        tick(game_object, z_physics);
        ticks += 1;
    }
    ticks
}

fn within(actual: f32, expected: f32, tolerance: f32) -> bool {
    (actual - expected).abs() <= tolerance
}

#[test]
fn aerial_mob_keeps_falling_before_it_is_removed() {
    let context = aerial_context();
    let game_object = aerial_object(&context, game_config::AERIAL_MOB_INIT_HEIGHT);
    let z_physics = game_object.get_component::<ZPhysics>().unwrap();
    let mob = add(&game_object, TestMob::new(&game_object, 10));
    let listener = listener(&game_object);

    mob.apply_damage(hit(10));

    assert_eq!(game_object.get_status(), Status::Dying);
    assert!(!game_object.is_destroyed());
    assert_eq!(listener.notifications.get(), 0);

    let ticks = simulate_until_destroyed(&game_object, &z_physics);

    assert!(game_object.is_destroyed());
    assert!(within(
        game_object.get_position().y,
        z_physics.get_ground_y(),
        0.01
    ));
    assert_eq!(listener.notifications.get(), 1);
    // the fall has to take a noticeable amount of frames, not a single one
    assert!(ticks > 10, "fell in {ticks} ticks");
}

#[test]
fn dying_aerial_mob_stops_acting_and_cannot_be_hit_or_targeted() {
    let context = aerial_context();
    let game_object = aerial_object(&context, game_config::AERIAL_MOB_INIT_HEIGHT);
    let z_physics = game_object.get_component::<ZPhysics>().unwrap();
    let mob = add(&game_object, TestMob::new(&game_object, 10));
    let behavior = Rc::new(CountingComponent {
        base: ComponentBase::new(&game_object),
        updates: Cell::new(0),
    });
    game_object.add_component(behavior.clone());
    game_object.flush_components();

    mob.apply_damage(hit(10));
    let hp_on_death = mob.get_hp();

    tick(&game_object, &z_physics);
    tick(&game_object, &z_physics);

    mob.on_damaged(hit(5));

    assert_eq!(mob.get_hp(), hp_on_death);
    assert_eq!(game_object.get_status(), Status::Dying);
    assert_eq!(behavior.updates.get(), 0);
    let enemy = aerial_body(
        &context,
        Master::RightPlayer,
        PrefabType::ZapMouse,
        Vector3::new(9.0, 0.0, 5.0),
    );
    assert!(!target_relation::can_attack(&enemy, &game_object));
}

#[test]
fn dying_status_is_kept_until_the_mob_is_removed() {
    let context = aerial_context();
    let game_object = aerial_object(&context, game_config::AERIAL_MOB_INIT_HEIGHT);
    let mob = add(&game_object, TestMob::new(&game_object, 10));

    mob.apply_damage(hit(10));
    game_object.set_status(Status::Idle);
    game_object.set_status(Status::Damaged);

    assert_eq!(game_object.get_status(), Status::Dying);

    game_object.destroy();

    assert_eq!(game_object.get_status(), Status::Destroyed);
}

#[test]
fn ground_mob_is_removed_immediately() {
    let context = aerial_context();
    let game_object = aerial_body(
        &context,
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::ZERO,
    );
    game_object.add_component(ZPhysics::new(&game_object));
    game_object.flush_components();
    let mob = add(&game_object, TestMob::new(&game_object, 10));
    let listener = listener(&game_object);

    mob.apply_damage(hit(10));

    assert_eq!(game_object.get_status(), Status::Destroyed);
    assert_eq!(listener.notifications.get(), 1);
}

#[test]
fn aerial_mob_already_on_the_ground_is_removed_immediately() {
    let context = aerial_context();
    let game_object = aerial_object(&context, 0.0);
    let mob = add(&game_object, TestMob::new(&game_object, 10));
    let listener = listener(&game_object);

    mob.apply_damage(hit(10));

    assert_eq!(game_object.get_status(), Status::Destroyed);
    assert_eq!(listener.notifications.get(), 1);
}

#[test]
fn aerial_mob_that_dies_at_a_point_is_removed_where_it_was_hit() {
    let context = aerial_context();
    let game_object = aerial_object(&context, game_config::AERIAL_MOB_INIT_HEIGHT);
    let death_height = game_object.get_position().y;
    let mob = add(&game_object, TestMob::point_death(&game_object, 10));
    let listener = listener(&game_object);

    mob.apply_damage(hit(10));

    assert_eq!(game_object.get_status(), Status::Destroyed);
    assert_eq!(listener.notifications.get(), 1);
    assert!(within(game_object.get_position().y, death_height, 0.01));
}
