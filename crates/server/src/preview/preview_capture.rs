//! Port of `J/preview/PreviewCapture.java`: one headless capture context that runs the
//! production magic and prefab code against a parameter snapshot and records compact v2 frames.
//!
//! Java subclasses `GameContext` anonymously; the port passes [`PreviewContextHooks`] to
//! [`GameContext::with_hooks`]. Java's `PreviewConstruction` recreates each magic and prefab
//! initializer with the capture's `Parameters`; Rust implementations are stateless and read the
//! parameters from the context, so the registered ones are used as they are.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ac_sim::component_interfaces;
use ac_sim::game::config::game_tick_properties::DEFAULT_TICK_RATE;
use ac_sim::game::domain::game_session_data::GameSessionData;
use ac_sim::game::domain::magic::magic::{BoundMagic, Magic};
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::object::component::component::{Component, ComponentBase};
use ac_sim::game::domain::object::component::damageable::Damageable;
use ac_sim::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use ac_sim::game::domain::object::component::gauge_component::GaugeComponent;
use ac_sim::game::domain::object::component::mob::mob::{Mob, MobBase};
use ac_sim::game::domain::object::component::mob_status_hooks::SpeedHolder;
use ac_sim::game::domain::object::component::path_spawner::PathSpawner;
use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::collidable::Collidable;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::physic::z_physics::ZPhysics;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::domain::player_data::PlayerData;
use ac_sim::game::domain::pve::pve_health_mob::PveHealthMob;
use ac_sim::game::dto::Master;
use ac_sim::game::dto::frame::game_event_dto::GameEventDto;
use ac_sim::game::dto::frame::objects_info_dto::ObjectsInfoDto;
use ac_sim::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use ac_sim::game::service::game_context::{GameContext, GameContextHooks};
use ac_sim::game::service::game_timer::{GameTimer, SystemClock};
use ac_sim::game::service::mana_charger::ManaCharger;
use ac_sim::game::service::objects_info_dto_builder::ObjectsInfoDtoBuilder;
use ac_sim::game::service::system::game_object_add_remote_system::GameObjectAddRemoteSystem;
use ac_sim::game::service::system::game_object_state_initial_system::GameObjectStateInitialSystem;
use ac_sim::game::service::system::game_system::GameSystem;
use ac_sim::game::service::system::physic_system::PhysicSystem;
use ac_sim::game::util::random::{JavaRandom, RandomGenerator};
use serde::{Deserialize, Serialize};

use super::preview_parameters::PreviewParameters;
use super::preview_properties::PreviewProperties;

/// Recorded at the shared servers' rate; the client replays the clip by its `frameDuration`.
pub const DT: f32 = 1.0 / DEFAULT_TICK_RATE as f32;

const SOURCE: &str = "server; current parameter snapshot; production simulation; passive targets";

// The context is never run by a loop, so its timer is never read for a match result; Java passes
// null. Any value works; this is the ordinary three minute match.
const UNUSED_TIMER_DURATION_MILLIS: i64 = 180_000;
const UNUSED_FEVER_DURATION_MILLIS: i64 = 60_000;

/// Raised (as a panic payload) when the preview worker is told to stop mid-capture: Java's
/// `CancellationException` on an interrupted thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewCancelled;

/// One magic's compact v2 recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewClip {
    pub version: i32,
    pub magic: String,
    pub frame_duration: f32,
    pub source: String,
    pub scenarios: Vec<PreviewScenario>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewScenario {
    pub id: String,
    pub label_ko: String,
    pub label_en: String,
    pub duration: f32,
    pub frames: Vec<PreviewFrame>,
    pub fixture_target_ids: Vec<i32>,
    pub parameters: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewFrame {
    pub time: f64,
    pub objects: ObjectsInfoDto,
    pub events: Vec<GameEventDto>,
}

/// What every capture of one recording shares: Java's constructor arguments of the scenario
/// registries, plus the RNG seed (none in production) and the worker's stop flag.
pub struct PreviewSetup<'a> {
    pub inputs: &'a BTreeMap<String, f64>,
    pub prefabs: &'a Arc<PrefabProvider>,
    /// The parsed magics by name (`DatabaseMagicParser.getAllMagics`).
    pub magics: &'a BTreeMap<String, Arc<BoundMagic>>,
    /// The magic beans, for the scenarios that construct a magic class directly.
    pub registry: &'a MagicRegistry,
    pub limits: &'a PreviewProperties,
    /// `None` draws like production (`JavaRandom::from_entropy`); a seed makes captures repeat.
    pub rng_seed: Option<i64>,
    pub cancel: Option<&'a AtomicBool>,
}

/// The `GameContext` methods Java's anonymous subclass overrides.
struct PreviewContextHooks {
    max_objects: i32,
    creating_target: Cell<bool>,
}

impl GameContextHooks for PreviewContextHooks {
    fn suppresses_death_fields(&self) -> bool {
        true
    }

    fn initialize_prefab(&self, context: &GameContext, object: &GameObjectRef) -> bool {
        if self.creating_target.get() {
            object.add_collider(CircleCollider::new(object, 0.35, true));
            object.add_component(PassiveTarget::new(object));
            object.add_component(RigidBody::new(object, 10));
            if object.get_position().y == 0.0 {
                object.add_component(ZPhysics::new(object));
            }
            object.add_component(CommonEffectReceiver::new(object));
        } else if object.get_type() != PrefabType::Player {
            let Some(initializer) = context.prefab_provider().get(object.get_type()) else {
                panic!("Missing preview prefab: {:?}", object.get_type());
            };
            initializer.initialize(object);
        }
        true
    }

    fn before_create_game_object(&self, context: &GameContext) {
        let data = context.get_game_session_data();
        let count = data.game_objects_ref().len() + data.game_objects_to_add_len();
        if count as i64 >= self.max_objects as i64 {
            panic!("Preview object limit exceeded");
        }
    }

    fn on_object_initialization_failed(&self, object: &GameObjectRef, error: &str) {
        panic!(
            "Preview object failed to initialize: {:?}: {error}",
            object.get_type()
        );
    }
}

pub struct PreviewCapture<'a> {
    pub parameters: Arc<PreviewParameters>,
    pub context: Rc<GameContext>,
    magics: &'a BTreeMap<String, Arc<BoundMagic>>,
    registry: &'a MagicRegistry,
    limits: PreviewProperties,
    cancel: Option<&'a AtomicBool>,
    hooks: Rc<PreviewContextHooks>,
    fixture_targets: RefCell<Vec<GameObjectRef>>,
    ids: RefCell<HashMap<i32, i32>>,
    // Java's stageSwarm writes into the position vector the pending CreatedObjectDto holds, so
    // the create entry shows the staged position. Rust DTOs copy the position; the capture puts
    // the staged one back when the entry is recorded.
    staged_positions: RefCell<HashMap<i32, Vector3>>,
}

impl<'a> PreviewCapture<'a> {
    pub fn new(setup: &PreviewSetup<'a>) -> Self {
        let parameters = Arc::new(PreviewParameters::new(setup.inputs.clone()));
        let sim_parameters = Parameters::new(parameters.clone());
        // Java's `new ManaCharger(parameters)` reads nothing: `MAX_MANA` is a static that the
        // Spring bean's @PostConstruct filled from the database. Read the same value without
        // recording it as a capture input.
        let max_mana = setup
            .inputs
            .get("player.max_mana")
            .map_or(0, |value| *value as i32);
        let data = GameSessionData::new(
            PlayerData::new(ManaCharger::with_max_mana(max_mana)),
            PlayerData::new(ManaCharger::with_max_mana(max_mana)),
        );
        let hooks = Rc::new(PreviewContextHooks {
            max_objects: setup.limits.max_objects,
            creating_target: Cell::new(false),
        });
        let rng: Box<dyn RandomGenerator> = match setup.rng_seed {
            Some(seed) => Box::new(JavaRandom::new(seed)),
            None => Box::new(JavaRandom::from_entropy()),
        };
        let context = GameContext::with_hooks(
            sim_parameters,
            data,
            GameTimer::with_durations(
                UNUSED_TIMER_DURATION_MILLIS,
                UNUSED_FEVER_DURATION_MILLIS,
                Rc::new(SystemClock),
            ),
            setup.prefabs.clone(),
            hooks.clone(),
            rng,
        );
        context.set_objects_info_dto_builder(Rc::new(ObjectsInfoDtoBuilder::new()));
        context.set_delta_time(DT);
        GameObject::new(
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::new(2.0, 0.0, 5.0),
            &context,
        );
        Self {
            parameters,
            context,
            magics: setup.magics,
            registry: setup.registry,
            limits: setup.limits.clone(),
            cancel: setup.cancel,
            hooks,
            fixture_targets: RefCell::new(Vec::new()),
            ids: RefCell::new(HashMap::new()),
            staged_positions: RefCell::new(HashMap::new()),
        }
    }

    /// `magic(name)`: the parsed magic of that name.
    pub fn magic(&self, name: &str) -> Arc<dyn Magic> {
        match self.magics.get(name) {
            Some(magic) => magic.implementation().clone(),
            None => panic!("Unknown preview magic: {name}"),
        }
    }

    /// `new XxxMagic(parameters)` in the scenario registries: the bean of that class.
    pub fn bean(&self, bean_name: &str) -> Arc<dyn Magic> {
        match self.registry.get_bean(bean_name) {
            Some(magic) => magic,
            None => panic!("Unknown preview magic: {bean_name}"),
        }
    }

    /// Whether the parsed magic of that name is a `magic.implement.shoot` class.
    pub fn is_shoot_magic(&self, name: &str) -> bool {
        if !self.magics.contains_key(name) {
            panic!("Unknown preview magic: {name}");
        }
        shoot_magic_names().contains(name)
    }

    /// A passive fixture: an `ElectricSlime`-typed body with a 10000 hp mob, a trigger collider,
    /// a rigid body, ground physics on the ground and the common effect receiver.
    pub fn target(&self, master: Master, x: f32, y: f32, z: f32) -> GameObjectRef {
        self.hooks.creating_target.set(true);
        let created = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            GameObject::new(
                master,
                PrefabType::ElectricSlime,
                Vector3::new(x, y, z),
                &self.context,
            )
        }));
        self.hooks.creating_target.set(false);
        let object = created.unwrap_or_else(|payload| std::panic::resume_unwind(payload));
        self.fixture_targets.borrow_mut().push(object.clone());
        object
    }

    /// `cast(magic, position)`: runs the magic for the left player and returns what it queued.
    pub fn cast(&self, magic: &dyn Magic, position: Vector3) -> Vec<GameObjectRef> {
        let before: HashSet<*const GameObject> = self
            .context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .iter()
            .map(Rc::as_ptr)
            .collect();
        magic.run(&self.context, Master::LeftPlayer, position);
        self.context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .into_iter()
            .filter(|object| !before.contains(&Rc::as_ptr(object)))
            .collect()
    }

    /// The first pending object of that type.
    pub fn pending(&self, prefab_type: PrefabType) -> GameObjectRef {
        self.context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .into_iter()
            .find(|object| object.get_type() == prefab_type)
            .unwrap_or_else(|| panic!("No value present: pending {prefab_type:?}"))
    }

    /// Lines the pending swarm of that type up at `x`, 0.8 apart around z = 5.
    pub fn stage_swarm(&self, prefab_type: PrefabType, x: f32) {
        let swarm: Vec<GameObjectRef> = self
            .context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .into_iter()
            .filter(|object| object.get_type() == prefab_type)
            .collect();
        let count = swarm.len();
        for (index, object) in swarm.iter().enumerate() {
            let previous = object.get_position();
            let mut position = previous;
            position.x = x;
            position.z = 5.0 + (index as f32 - (count as f32 - 1.0) / 2.0) * 0.8;
            object.set_position_in_place(position);
            for path_spawner in object.get_components::<PathSpawner>() {
                path_spawner.move_with_unmoved_object(previous, position);
            }
            self.staged_positions
                .borrow_mut()
                .insert(object.get_id(), position);
        }
    }

    fn id(&self, original: i32) -> i32 {
        let mut ids = self.ids.borrow_mut();
        let next = ids.len() as i32 + 1;
        *ids.entry(original).or_insert(next)
    }

    fn check_cancelled(&self) {
        if self
            .cancel
            .is_some_and(|cancel| cancel.load(Ordering::Relaxed))
        {
            std::panic::panic_any(PreviewCancelled);
        }
    }

    /// Records one scenario of `magic` into `clips`, running `action(tick)` at the top of every
    /// tick. Panics, as Java throws, when a limit is exceeded or the simulation fails.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        clips: &mut BTreeMap<String, PreviewClip>,
        magic: &str,
        scenario_id: &str,
        label_ko: &str,
        label_en: &str,
        duration: f32,
        mut action: impl FnMut(i32),
    ) {
        // Math.round(float): floor(x + 0.5)
        let ticks = (duration / DT + 0.5).floor() as i32;
        if ticks <= 0 || ticks > self.limits.max_ticks {
            panic!("Preview tick limit exceeded");
        }
        let clip = clips
            .entry(magic.to_string())
            .or_insert_with(|| PreviewClip {
                version: 2,
                magic: magic.to_string(),
                frame_duration: DT,
                source: SOURCE.to_string(),
                scenarios: Vec::new(),
            });
        let mut frames = Vec::with_capacity(ticks as usize);
        let mut lifecycle = GameObjectAddRemoteSystem;
        let mut reset = GameObjectStateInitialSystem;
        let mut physics = PhysicSystem::new();
        lifecycle.update(&self.context);
        let mut recorded_bytes: i64 = 0;
        for tick in 0..ticks {
            self.check_cancelled();
            reset.update(&self.context);
            action(tick);
            for object in self.context.get_active_game_objects() {
                object.update();
            }
            physics.update(&self.context);
            lifecycle.update(&self.context);
            for object in self.context.get_active_game_objects() {
                object.apply_update();
            }
            let mut objects = self.context.get_objects_info_dto();
            {
                let mut staged = self.staged_positions.borrow_mut();
                for entry in &mut objects.create {
                    if let Some(position) = staged.remove(&entry.id) {
                        entry.position = position;
                    }
                }
            }
            for entry in &mut objects.create {
                entry.id = self.id(entry.id);
            }
            for entry in &mut objects.update {
                entry.id = self.id(entry.id);
            }
            for projectile in &mut objects.projectile {
                for endpoint in [&mut projectile.start, &mut projectile.end] {
                    if let ProjectileTarget::Reference(reference) = endpoint {
                        reference.id = self.id(reference.id);
                    }
                }
            }
            let mut events = self.context.drain_events::<GameEventDto>();
            for event in &mut events {
                event.actor_id = self.id(event.actor_id);
                event.target_id = self.id(event.target_id);
            }
            let frame = PreviewFrame {
                time: tick as f64 * DT as f64,
                objects,
                events,
            };
            recorded_bytes += serde_json::to_vec(&frame)
                .map(|bytes| bytes.len() as i64)
                .unwrap_or(0);
            if recorded_bytes > self.limits.max_clip_bytes as i64 {
                panic!("Preview frame byte limit exceeded");
            }
            frames.push(frame);
            self.context.increment_frame_num();
        }
        let ids = self.ids.borrow();
        let mut fixture_target_ids: Vec<i32> = self
            .fixture_targets
            .borrow()
            .iter()
            .filter_map(|object| ids.get(&object.get_id()).copied())
            .collect();
        fixture_target_ids.sort_unstable();
        clip.scenarios.push(PreviewScenario {
            id: scenario_id.to_string(),
            label_ko: label_ko.to_string(),
            label_en: label_en.to_string(),
            duration,
            frames,
            fixture_target_ids,
            parameters: self.parameters.reads(),
        });
    }
}

impl Drop for PreviewCapture<'_> {
    /// `close()`. No onDestroy callbacks: cleanup must not spawn death/trail objects into a
    /// finished capture.
    fn drop(&mut self) {
        let data = self.context.get_game_session_data();
        let objects = std::mem::take(&mut *data.game_objects().borrow_mut());
        let pending = data.take_game_objects_to_add();
        self.context.drain_events::<GameEventDto>();
        drop((objects, pending));
    }
}

/// The bean names `magic.implement.shoot` registers.
fn shoot_magic_names() -> &'static HashSet<&'static str> {
    static NAMES: std::sync::OnceLock<HashSet<&'static str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut registry = MagicRegistry::new();
        ac_sim::game::domain::magic::implement::shoot::register(&mut registry);
        registry.bean_names().collect()
    })
}

/// `PassiveTarget`: a mob that only takes hits, and dies when its hit points run out.
struct PassiveTarget {
    mob: MobBase,
}

impl PassiveTarget {
    fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), 10_000, 0.0),
        })
    }
}

impl Component for PassiveTarget {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn update(&self) {
        self.mob.update();
    }

    component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        Collidable
    );
}

impl Mob for PassiveTarget {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

impl Collidable for PassiveTarget {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

ac_sim::impl_mob_damageable!(PassiveTarget);
ac_sim::impl_mob_traits!(PassiveTarget);
