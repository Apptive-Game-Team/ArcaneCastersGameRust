//! The examples of `crates/sim/PORTING.md`, compiled and run, so the guide cannot drift from the
//! API. Keep the two in step.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use ac_sim::component_interfaces;
use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::damageable::Damageable;
use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::collidable::Collidable;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::physic::z_physics::ZPhysics;
use ac_sim::game::domain::object::component::{Component, ComponentBase};
use ac_sim::game::domain::object::prefab::{PrefabInitializer, PrefabProvider, PrefabType};
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::domain::parameter::{GameObjectKey, ParameterKey};
use ac_sim::game::domain::parameters::{MapParameterSource, Parameters};
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::util::synchronous_flow_publisher::FlowSubscription;

// ---- 1. a component: J/game/domain/object/component/TimedSelfDestroyer.java ----

pub struct TimedSelfDestroyer {
    base: ComponentBase,
    time_to_live: f32,
    elapsed_time: Cell<f32>,
    frozen: Cell<bool>,
}

impl TimedSelfDestroyer {
    pub fn new(game_object: &GameObject, time_to_live: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            time_to_live,
            elapsed_time: Cell::new(0.0),
            frozen: Cell::new(false),
        })
    }

    pub fn freeze(&self) {
        self.frozen.set(true);
    }

    pub fn recover_by(&self, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        self.elapsed_time
            .set((self.elapsed_time.get() - amount).max(0.0));
        self.game_object().apply_update();
    }
}

impl Component for TimedSelfDestroyer {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        if self.frozen.get() {
            self.frozen.set(false);
            return;
        }

        self.elapsed_time
            .set(self.elapsed_time.get() + self.game_context().get_delta_time());
        if self.elapsed_time.get() >= self.time_to_live {
            self.game_object().destroy();
        }
    }
}

// ---- 2. a prefab initializer: the shape of FireSlimePrefabInitializer.java ----

pub struct SlimePrefabInitializer {
    game_object_key: GameObjectKey,
}

impl PrefabInitializer for SlimePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireSlime
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let slime_parameters = context.get_parameters().object(self.game_object_key);
        // Java: gameObject.getComponents().add(...)
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            slime_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(TimedSelfDestroyer::new(game_object, 3.0));
    }
}

// ---- 3. interfaces, lookups, spawning, status changes, events, randomness ----

/// A component found by `dyn Collidable` and `dyn Damageable`.
pub struct Spiky {
    base: ComponentBase,
    hits: Cell<i32>,
    subscription: RefCell<Option<FlowSubscription>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HitEvent {
    pub attacker_id: i32,
    pub target_id: i32,
}

impl Spiky {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        let spiky = Rc::new(Self {
            base: ComponentBase::new(game_object),
            hits: Cell::new(0),
            subscription: RefCell::new(None),
        });
        // gameObject.subscribeStatusChange(this): keep a Weak in the callback
        let weak: Weak<Spiky> = Rc::downgrade(&spiky);
        let subscription = game_object.subscribe_status_change(move |event| {
            if let Some(spiky) = weak.upgrade() {
                if event.current == Status::Attack {
                    spiky.hits.set(spiky.hits.get() + 1);
                }
            }
        });
        *spiky.subscription.borrow_mut() = Some(subscription);
        spiky
    }
}

impl Collidable for Spiky {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        // another object's component: other.getComponent(RigidBody.class)
        if let Some(rigid_body) = other_object.get_component::<RigidBody>() {
            // a random draw goes through the context RNG; the guard lives for this statement only
            let angle = self.game_context().rng().next_double() * std::f64::consts::TAU;
            rigid_body.add_velocity(Vector3::new(angle.cos() as f32, 0.0, angle.sin() as f32));
        }
        // getComponent(Damageable.class): a trait lookup
        if let Some(damageable) = other_object.get_component::<dyn Damageable>() {
            damageable.on_damaged(
                AttackInfo::new(1, ElementType::Fire).with_attacker(&self.game_object()),
            );
        }
        // getGameContext().addEvent(GameEventDto.hit(...))
        self.game_context().add_event(HitEvent {
            attacker_id: self.game_object().get_id(),
            target_id: other_object.get_id(),
        });
    }
}

impl Damageable for Spiky {
    fn on_damaged(&self, _attack_info: AttackInfo) {
        // new GameObject(gameObject.getMaster(), PrefabType.FireField, gameObject.getPosition(), ...)
        let game_object = self.game_object();
        GameObject::new(
            game_object.get_master(),
            PrefabType::FireField,
            game_object.get_position(),
            &self.game_context(),
        );
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, _delay: f32) {
        self.on_damaged(attack_info);
    }
}

impl Component for Spiky {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn on_destroy(&self) {
        if let Some(subscription) = self.subscription.borrow_mut().take() {
            subscription.cancel();
        }
    }

    component_interfaces!(Collidable, Damageable);
}

fn context_with_slime() -> Rc<GameContext> {
    let parameters = Parameters::new(Arc::new(
        MapParameterSource::new()
            .with("fire_slime", "mass", 1.0)
            .with("fire_slime", "radius", 0.5),
    ));
    // Only the example initializer: the real ones for whatever else the example spawns need
    // rows this example does not supply.
    let mut provider = PrefabProvider::new();
    provider.register(
        "fire_slime_prefab",
        Arc::new(SlimePrefabInitializer {
            game_object_key: GameObjectKey::FireSlime,
        }),
    );
    GameContext::for_test_with(parameters, Arc::new(provider))
}

#[test]
fn the_prefab_initializer_builds_the_slime() {
    let context = context_with_slime();
    let slime = context.spawn(
        Master::LeftPlayer,
        PrefabType::FireSlime,
        Vector3::new(5.0, 0.0, 5.0),
    );

    assert_eq!(slime.get_status(), Status::Idle);
    assert_eq!(slime.get_component::<RigidBody>().unwrap().get_mass(), 1);
    assert!(slime.has_component::<ZPhysics>());
    assert_eq!(slime.first_circle_radius(false), Some(0.5));
    assert!(slime.get_element().has(ElementType::Fire));
}

#[test]
fn the_component_destroys_its_object_after_its_lifetime() {
    let context = context_with_slime();
    context.set_delta_time(1.0);
    let slime = context.spawn(
        Master::LeftPlayer,
        PrefabType::FireSlime,
        Vector3::new(5.0, 0.0, 5.0),
    );
    let destroyer = slime.get_component::<TimedSelfDestroyer>().unwrap();

    destroyer.freeze();
    slime.update(); // frozen: still 0
    slime.update(); // 1
    destroyer.recover_by(0.5); // 0.5
    slime.update(); // 1.5
    slime.update(); // 2.5
    assert!(!slime.is_destroyed());
    slime.update(); // 3.5 >= 3
    assert!(slime.is_destroyed());
}

#[test]
fn interfaces_lookups_spawning_status_events_and_randomness() {
    let context = context_with_slime();
    let spiky_object = context.spawn(
        Master::LeftPlayer,
        PrefabType::RockSlime,
        Vector3::new(5.0, 0.0, 5.0),
    );
    let spiky = Spiky::new(&spiky_object);
    spiky_object.add_component(spiky.clone());
    spiky_object.flush_components();
    let target = context.spawn(
        Master::RightPlayer,
        PrefabType::FireSlime,
        Vector3::new(6.0, 0.0, 5.0),
    );
    target.add_component(Spiky::new(&target));
    target.flush_components();

    let collidables = spiky_object.get_components::<dyn Collidable>();
    assert_eq!(collidables.len(), 1);
    collidables[0].on_collision_with_enemy(&target);

    assert_ne!(
        target.get_component::<RigidBody>().unwrap().get_velocity(),
        Vector3::ZERO
    );
    assert_eq!(
        context.drain_events::<HitEvent>(),
        [HitEvent {
            attacker_id: spiky_object.get_id(),
            target_id: target.get_id()
        }]
    );
    // the damaged target spawned a fire field (no initializer registered: it starts bare)
    let spawned = context
        .get_game_session_data()
        .game_objects_to_add_snapshot();
    assert_eq!(spawned.last().unwrap().get_type(), PrefabType::FireField);

    spiky_object.set_status(Status::Attack);
    assert_eq!(spiky.hits.get(), 1);
}
