//! Test doubles shared by the component tests (Java uses Mockito mocks and small test-local
//! subclasses of `Mob`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use super::combat_death_listener::CombatDeathListener;
use super::component::{Component, ComponentBase};
use super::damageable::Damageable;
use super::mob::mob::{Mob, MobBase};
use super::mob_status_hooks::{SpeedHolder, StunnableBehavior};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameters::{MapParameterSource, Parameters};
use crate::game::domain::stat::Stat;
use crate::game::dto::Master;
use crate::game::service::game_context::{GameContext, GameObjectObserver};
use crate::game::util::physics::Physics;

pub(crate) fn context() -> Rc<GameContext> {
    GameContext::for_test()
}

pub(crate) fn context_with_parameters(rows: &[(&str, &str, f64)]) -> Rc<GameContext> {
    let mut source = MapParameterSource::new();
    for (game_object, parameter, value) in rows {
        source.insert(game_object, parameter, *value);
    }
    GameContext::for_test_with(
        Parameters::new(Arc::new(source)),
        Arc::new(PrefabProvider::standard()),
    )
}

/// What a Java test gets from `new GameObject(.., mock(GameContext.class))`: an object that is
/// not queued and not started.
pub(crate) fn detached(
    context: &GameContext,
    master: Master,
    prefab_type: PrefabType,
    position: Vector3,
) -> GameObjectRef {
    GameObject::new_detached(master, prefab_type, position, context)
}

/// A `Physics` that answers every query with a fixed list and records the box queries.
#[derive(Default)]
pub(crate) struct FixedPhysics {
    pub objects: RefCell<Vec<GameObjectRef>>,
    pub box_queries: RefCell<Vec<(Vector3, Vector3)>>,
    pub sphere_queries: Cell<usize>,
}

impl Physics for FixedPhysics {
    fn overlap_sphere_all(&self, _position: Vector3, _radius: f32) -> Vec<GameObjectRef> {
        self.sphere_queries.set(self.sphere_queries.get() + 1);
        self.objects.borrow().clone()
    }

    fn raycast_all(
        &self,
        _origin: Vector3,
        _direction: Vector3,
        _max_distance: f32,
    ) -> Vec<crate::game::util::raycast_hit::RaycastHit> {
        Vec::new()
    }

    fn overlap_box_all(&self, center: Vector3, size: Vector3) -> Vec<GameObjectRef> {
        self.box_queries.borrow_mut().push((center, size));
        self.objects.borrow().clone()
    }

    fn raycast(
        &self,
        _object: &GameObject,
        _direction: Vector3,
        _distance: f32,
    ) -> Option<GameObjectRef> {
        None
    }
}

#[derive(Default)]
pub(crate) struct RecordingObserver {
    pub created: RefCell<Vec<GameObjectRef>>,
}

impl GameObjectObserver for RecordingObserver {
    fn create_game_object(&self, game_object: &GameObjectRef) {
        self.created.borrow_mut().push(game_object.clone());
    }

    fn update_game_object(&self, _game_object: &GameObjectRef) {}
}

/// The test-local `Mob` subclass: loses hp, runs the combat death listeners and destroys the
/// object at zero.
pub(crate) struct TestMob {
    mob: MobBase,
}

impl TestMob {
    pub fn new(game_object: &GameObject, max_hp: i32, speed: f32) -> Rc<Self> {
        Rc::new_cyclic(|this: &std::rc::Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, speed),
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

    fn apply_damage(&self, attack_info: AttackInfo) {
        self.mob.set_hp(self.mob.hp() - attack_info.get_damage());
        if self.mob.hp() <= 0 && !self.game_object().is_destroyed() {
            for listener in self
                .game_object()
                .get_components::<dyn CombatDeathListener>()
            {
                listener.on_combat_death();
            }
            self.game_object().destroy();
        }
    }
}

impl SpeedHolder for TestMob {
    fn get_speed(&self) -> &RefCell<Stat> {
        self.mob.speed()
    }
}

impl Damageable for TestMob {
    fn on_damaged(&self, attack_info: AttackInfo) {
        self.apply_damage(attack_info);
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, _delay: f32) {
        self.apply_damage(attack_info);
    }
}

impl Component for TestMob {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    component_interfaces!(Mob, SpeedHolder, Damageable);
}

/// A `Damageable` that records the hits it takes.
pub(crate) struct RecordingDamageable {
    base: ComponentBase,
    pub hits: RefCell<Vec<(AttackInfo, f32)>>,
}

impl RecordingDamageable {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            hits: RefCell::new(Vec::new()),
        })
    }
}

impl Damageable for RecordingDamageable {
    fn on_damaged(&self, attack_info: AttackInfo) {
        self.hits.borrow_mut().push((attack_info, 0.0));
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.hits.borrow_mut().push((attack_info, delay));
    }
}

impl Component for RecordingDamageable {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Damageable);
}

/// A `BehaviorMob` stand-in that records stun and idle calls.
pub(crate) struct TestBehavior {
    base: ComponentBase,
    pub stuns: RefCell<Vec<f32>>,
    pub idles: Cell<i32>,
    attack_interval: RefCell<Stat>,
}

impl TestBehavior {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            stuns: RefCell::new(Vec::new()),
            idles: Cell::new(0),
            attack_interval: RefCell::new(Stat::new(1.0)),
        })
    }
}

impl StunnableBehavior for TestBehavior {
    fn set_stun(&self, duration: f32) {
        self.stuns.borrow_mut().push(duration);
    }

    fn set_idle(&self) {
        self.idles.set(self.idles.get() + 1);
    }

    fn get_attack_interval(&self) -> &RefCell<Stat> {
        &self.attack_interval
    }
}

impl Component for TestBehavior {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(StunnableBehavior);
}
