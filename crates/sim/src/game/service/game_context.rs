//! Port of `J/game/service/GameContext.java`.
//!
//! One per session, shared as `Rc<GameContext>` on the session's loop thread. It is `!Send`:
//! build it on the thread that runs the loop. Other threads reach it only through
//! [`GameContext::action_sender`].
//!
//! The session-level collaborators Java keeps as context fields have typed getters: the session
//! object, the result checker, the magic parser and input handler, the card select visualizer,
//! the objects info builder (which is also the [`GameObjectObserver`]), plus the end-of-game
//! [`SessionHooks`] and the [`BotControl`] that Java reaches through the loop. `init` wires them
//! as Java's `GameContext.init` does. Anything else a later track needs (the flow field
//! navigation, PVE state) is kept as a typed session service: `insert_service(Rc<T>)` once at
//! session setup, `service::<T>()` wherever Java calls the getter. Java's `getGameLoop()` has no
//! counterpart: what callers read through it is reachable from here (`get_bot_control`) or handed
//! to them by the loop (the last snapshot).

use std::any::{Any, TypeId};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use tracing::error;

use super::card_select_visualizer::{CardSelectEffects, CardSelectVisualizer};
use super::game_action_queue::{GameActionQueue, GameActionSender};
use super::game_timer::{GameTimer, SystemClock};
use super::magic_input_handler::{MagicInputHandler, MagicLookup};
use super::mana_charger::ManaCharger;
use super::objects_info_dto_builder::ObjectsInfoDtoBuilder;
use super::result_checker::{ResultChecker, StandardResultChecker};
use super::session_hooks::{NoSessionHooks, SessionHooks};
use super::word_online_loop::BotControl;
use crate::game::config::game_tick_properties::{self, DEFAULT_TICK_RATE, InvalidTickRate};
use crate::game::domain::game_session_data::GameSessionData;
use crate::game::domain::map::terrain::Terrain;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameters::Parameters;
use crate::game::domain::player_data::PlayerData;
use crate::game::domain::session_object::SessionObject;
use crate::game::dto::frame::objects_info_dto::ObjectsInfoDto;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::{Master, Status};
use crate::game::util::panics::panic_message;
use crate::game::util::physics::Physics;
use crate::game::util::random::{JavaRandom, RandomGenerator};
use crate::game::util::simple_physics::SimplePhysics;

/// The client-facing record of object changes: `ObjectsInfoDtoBuilder` implements it (the
/// protocol track). Java calls it through `GameContext.createGameObject` and
/// `updateGameObject`. With no observer set, creation still queues and starts the object and
/// updates go nowhere, which is what Java tests get from a context with the builder cut off.
pub trait GameObjectObserver {
    /// The object was created and started successfully (`CreatedObjectDto`).
    fn create_game_object(&self, game_object: &GameObjectRef);
    /// The object's status, position, master, effects or gauges changed (`UpdatedObjectDto`).
    fn update_game_object(&self, game_object: &GameObjectRef);
}

/// The methods Java subclasses of `GameContext` override (offline capture and preview
/// contexts). The defaults are the ordinary session's behavior.
pub trait GameContextHooks {
    /// True only when a context supplied its own initialization. Ordinary sessions use the
    /// provider.
    fn initialize_prefab(&self, _context: &GameContext, _game_object: &GameObjectRef) -> bool {
        false
    }

    fn suppresses_death_fields(&self) -> bool {
        false
    }

    /// Ordinary matches isolate one failed object. Offline captures reject the incomplete
    /// recording.
    fn on_object_initialization_failed(&self, _game_object: &GameObjectRef, _error: &str) {}

    /// Runs first in `createGameObject`, before the object is queued. The preview capture
    /// overrides `createGameObject` to enforce its object limit here; a panic propagates to the
    /// code that created the object, as the Java exception does.
    fn before_create_game_object(&self, _context: &GameContext) {}
}

/// The ordinary session: every hook at its default.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultHooks;

impl GameContextHooks for DefaultHooks {}

/// For tests: an object whose prefab has no registered initializer starts bare (no colliders,
/// no components) instead of failing, so a test can build the object by hand the way a Java test
/// does against a mocked context. Prefabs that have an initializer still run it.
#[derive(Debug, Default, Clone, Copy)]
pub struct LenientPrefabHooks;

impl GameContextHooks for LenientPrefabHooks {
    fn initialize_prefab(&self, context: &GameContext, game_object: &GameObjectRef) -> bool {
        !context.prefab_provider().contains(game_object.get_type())
    }
}

/// Where object ids come from. Java uses one static counter for every session in the process;
/// [`ObjectIdSource::Global`] keeps that. A test or a parity run can number each context from 0.
#[derive(Debug)]
pub enum ObjectIdSource {
    Global,
    Local(Cell<i32>),
}

static GLOBAL_OBJECT_ID: AtomicI32 = AtomicI32::new(0);

type ObjectInitializer = Rc<dyn Fn(&GameObjectRef)>;

pub struct GameContext {
    self_ref: Weak<GameContext>,
    game_timer: RefCell<GameTimer>,
    game_session_data: GameSessionData,
    frame_num: Cell<i32>,
    card_hover_leases: RefCell<HashMap<i64, Instant>>,
    parameters: Parameters,
    physics: RefCell<Rc<dyn Physics>>,
    // Frames per second this session's loop runs at. The loop factory sets the configured default
    // and a session may override it before the loop starts; nothing changes it mid-match.
    tick_rate: Cell<i32>,
    // The measured length of the previous frame, never zero. Starts at one nominal frame so the
    // first frame advances every timer by the same amount the following ones do.
    delta_time: Cell<f32>,
    // events by type, each list in the order added (Java: List<GameEventDto>)
    events: RefCell<HashMap<TypeId, Box<dyn Any>>>,
    action_queue: Arc<GameActionQueue<GameContext>>,
    // Where the water is. Set once before the first frame; the pathfinding and the placement
    // check read it from here, and the water cells build their colliders from it.
    terrain: Cell<&'static Terrain>,
    object_initializer: RefCell<Option<ObjectInitializer>>,
    hooks: RefCell<Rc<dyn GameContextHooks>>,
    observer: RefCell<Option<Rc<dyn GameObjectObserver>>>,
    prefab_provider: Arc<PrefabProvider>,
    rng: RefCell<Box<dyn RandomGenerator>>,
    services: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    object_ids: ObjectIdSource,
    session_object: RefCell<Option<Arc<SessionObject>>>,
    result_checker: RefCell<Option<Rc<dyn ResultChecker>>>,
    magic_parser: RefCell<Option<Arc<dyn MagicLookup + Send + Sync>>>,
    magic_input_handler: RefCell<Option<Rc<MagicInputHandler>>>,
    card_select_effects: RefCell<Option<Arc<dyn CardSelectEffects>>>,
    card_select_visualizer: RefCell<Option<Rc<CardSelectVisualizer>>>,
    objects_info_dto_builder: RefCell<Option<Rc<ObjectsInfoDtoBuilder>>>,
    session_hooks: RefCell<Rc<dyn SessionHooks>>,
    bot_control: RefCell<Option<Rc<dyn BotControl>>>,
}

impl GameContext {
    /// The production constructor. The RNG starts unseeded (`new Random()`), ids come from the
    /// process-wide counter, the physics queries run over the session's object list, and the
    /// terrain is the open arena until the loop sets it.
    pub fn new(
        parameters: Parameters,
        game_session_data: GameSessionData,
        game_timer: GameTimer,
        prefab_provider: Arc<PrefabProvider>,
    ) -> Rc<Self> {
        Self::build(
            parameters,
            game_session_data,
            game_timer,
            prefab_provider,
            Rc::new(DefaultHooks),
            Box::new(JavaRandom::from_entropy()),
            ObjectIdSource::Global,
        )
    }

    /// A context for tests: empty parameters, a 180 s match, [`LenientPrefabHooks`], ids numbered
    /// from 0, and the RNG seeded with 0. Only the terrain and wall initializers are registered,
    /// because they need no parameter rows; every other prefab stays bare so a test does not have
    /// to supply rows for initializers it is not about. Use [`Self::for_test_with`] with
    /// [`PrefabProvider::standard`] to run the real initializers.
    pub fn for_test() -> Rc<Self> {
        let mut provider = PrefabProvider::new();
        crate::game::domain::object::prefab::implement::terrain::register(&mut provider);
        provider.register(
            "wall_prefab",
            Arc::new(crate::game::domain::object::prefab::implement::misc::wall_prefab_initializer::WallPrefabInitializer),
        );
        Self::for_test_with(Parameters::empty(), Arc::new(provider))
    }

    pub fn for_test_with(parameters: Parameters, prefab_provider: Arc<PrefabProvider>) -> Rc<Self> {
        let session_data = GameSessionData::new(
            PlayerData::new(ManaCharger::with_max_mana(10)),
            PlayerData::new(ManaCharger::with_max_mana(10)),
        );
        let timer = GameTimer::with_durations(180_000, 60_000, Rc::new(SystemClock));
        Self::build(
            parameters,
            session_data,
            timer,
            prefab_provider,
            Rc::new(LenientPrefabHooks),
            Box::new(JavaRandom::new(0)),
            ObjectIdSource::Local(Cell::new(0)),
        )
    }

    /// A context with its own [`GameContextHooks`] and RNG: what a Java subclass of `GameContext`
    /// built outside a session (the magic preview capture) gets. Ids are numbered from 1 so that
    /// no object has id 0, which events use for "no target", as with Java's process-wide
    /// counter, where 0 went to the first object the process ever made.
    pub fn with_hooks(
        parameters: Parameters,
        game_session_data: GameSessionData,
        game_timer: GameTimer,
        prefab_provider: Arc<PrefabProvider>,
        hooks: Rc<dyn GameContextHooks>,
        rng: Box<dyn RandomGenerator>,
    ) -> Rc<Self> {
        Self::build(
            parameters,
            game_session_data,
            game_timer,
            prefab_provider,
            hooks,
            rng,
            ObjectIdSource::Local(Cell::new(1)),
        )
    }

    fn build(
        parameters: Parameters,
        game_session_data: GameSessionData,
        game_timer: GameTimer,
        prefab_provider: Arc<PrefabProvider>,
        hooks: Rc<dyn GameContextHooks>,
        rng: Box<dyn RandomGenerator>,
        object_ids: ObjectIdSource,
    ) -> Rc<Self> {
        Rc::new_cyclic(|self_ref| {
            let physics: Rc<dyn Physics> =
                Rc::new(SimplePhysics::new(game_session_data.game_objects().clone()));
            GameContext {
                self_ref: self_ref.clone(),
                game_timer: RefCell::new(game_timer),
                game_session_data,
                frame_num: Cell::new(0),
                card_hover_leases: RefCell::new(HashMap::new()),
                parameters,
                physics: RefCell::new(physics),
                tick_rate: Cell::new(DEFAULT_TICK_RATE),
                delta_time: Cell::new(1.0 / DEFAULT_TICK_RATE as f32),
                events: RefCell::new(HashMap::new()),
                action_queue: Arc::new(GameActionQueue::new()),
                terrain: Cell::new(Terrain::none()),
                object_initializer: RefCell::new(None),
                hooks: RefCell::new(hooks),
                observer: RefCell::new(None),
                prefab_provider,
                rng: RefCell::new(rng),
                services: RefCell::new(HashMap::new()),
                object_ids,
                session_object: RefCell::new(None),
                result_checker: RefCell::new(None),
                magic_parser: RefCell::new(None),
                magic_input_handler: RefCell::new(None),
                card_select_effects: RefCell::new(None),
                card_select_visualizer: RefCell::new(None),
                objects_info_dto_builder: RefCell::new(None),
                session_hooks: RefCell::new(Rc::new(NoSessionHooks)),
                bot_control: RefCell::new(None),
            }
        })
    }

    /// This context as an `Rc`.
    pub fn rc(&self) -> Rc<GameContext> {
        self.self_ref
            .upgrade()
            .expect("a game context is only reachable through its Rc")
    }

    pub fn downgrade(&self) -> Weak<GameContext> {
        self.self_ref.clone()
    }

    pub(crate) fn next_object_id(&self) -> i32 {
        match &self.object_ids {
            ObjectIdSource::Global => GLOBAL_OBJECT_ID.fetch_add(1, Ordering::Relaxed),
            ObjectIdSource::Local(next) => {
                let id = next.get();
                next.set(id.wrapping_add(1));
                id
            }
        }
    }

    // ---- session wiring (Java: constructor injection and GameContext.init) ----

    /// The magic parser (a singleton in Java, injected into the context and its input handler).
    /// Builds the session's [`MagicInputHandler`] on it.
    pub fn set_magic_parser(&self, magic_parser: Arc<dyn MagicLookup + Send + Sync>) {
        *self.magic_input_handler.borrow_mut() =
            Some(Rc::new(MagicInputHandler::new(magic_parser.clone())));
        *self.magic_parser.borrow_mut() = Some(magic_parser);
    }

    /// The factory of the card selection effects (`CardSelectedStatusEffect`,
    /// `IdleAuraStatusEffect`); `init` hands it to the visualizer.
    pub fn set_card_select_effects(&self, effects: Option<Arc<dyn CardSelectEffects>>) {
        *self.card_select_effects.borrow_mut() = effects;
    }

    pub fn set_session_hooks(&self, session_hooks: Rc<dyn SessionHooks>) {
        *self.session_hooks.borrow_mut() = session_hooks;
    }

    pub fn set_bot_control(&self, bot_control: Option<Rc<dyn BotControl>>) {
        *self.bot_control.borrow_mut() = bot_control;
    }

    /// `init(sessionObject, gameLoop)`: binds the context to its session, deals both decks,
    /// creates the result checker and the objects info builder, and points the physics queries
    /// at the session's object list.
    pub fn init(&self, session_object: Arc<SessionObject>) {
        *self.card_select_visualizer.borrow_mut() = Some(Rc::new(CardSelectVisualizer::new(
            self.magic_parser.borrow().clone(),
            self.card_select_effects.borrow().clone(),
        )));
        self.game_session_data.init_card_deck(
            session_object.get_left_user_card_deck(),
            session_object.get_right_user_card_deck(),
        );
        *self.result_checker.borrow_mut() =
            Some(Rc::new(StandardResultChecker::new(session_object.clone())));
        let builder = Rc::new(ObjectsInfoDtoBuilder::new());
        self.set_observer(Some(builder.clone()));
        *self.objects_info_dto_builder.borrow_mut() = Some(builder);
        self.set_physics(Rc::new(SimplePhysics::new(
            self.game_session_data.game_objects().clone(),
        )));
        *self.session_object.borrow_mut() = Some(session_object);
    }

    pub fn get_session_object(&self) -> Option<Arc<SessionObject>> {
        self.session_object.borrow().clone()
    }

    /// `getResultChecker()`. Panics before `init`, where Java dereferences null.
    pub fn get_result_checker(&self) -> Rc<dyn ResultChecker> {
        self.try_get_result_checker()
            .expect("the result checker is created by GameContext::init")
    }

    pub fn try_get_result_checker(&self) -> Option<Rc<dyn ResultChecker>> {
        self.result_checker.borrow().clone()
    }

    /// `setResultChecker`: a PVE loop replaces the plain checker with its own.
    pub fn set_result_checker(&self, result_checker: Rc<dyn ResultChecker>) {
        *self.result_checker.borrow_mut() = Some(result_checker);
    }

    pub fn set_loser(&self, master: Master) {
        self.get_result_checker().set_loser(master);
    }

    pub fn get_magic_parser(&self) -> Option<Arc<dyn MagicLookup + Send + Sync>> {
        self.magic_parser.borrow().clone()
    }

    /// `getMagicInputHandler()`; `None` until a magic parser is set.
    pub fn get_magic_input_handler(&self) -> Option<Rc<MagicInputHandler>> {
        self.magic_input_handler.borrow().clone()
    }

    pub fn get_card_select_visualizer(&self) -> Option<Rc<CardSelectVisualizer>> {
        self.card_select_visualizer.borrow().clone()
    }

    /// `getObjectsInfoDtoBuilder()`: where components add projections. `None` before `init`.
    pub fn get_objects_info_dto_builder(&self) -> Option<Rc<ObjectsInfoDtoBuilder>> {
        self.objects_info_dto_builder.borrow().clone()
    }

    /// `getObjectsInfoDto()`: this frame's object changes, handed over once.
    ///
    /// Components queue their projections as [`ProjectileDto`] events (Java calls
    /// `objectsInfoDtoBuilder.createProjection` at the moment of the shot); they follow the
    /// builder's own projections in the order they were emitted.
    pub fn get_objects_info_dto(&self) -> ObjectsInfoDto {
        let mut objects_info_dto = self
            .get_objects_info_dto_builder()
            .map(|builder| builder.get_objects_info_dto())
            .unwrap_or_default();
        objects_info_dto
            .projectile
            .extend(self.drain_events::<ProjectileDto>());
        objects_info_dto
    }

    pub fn session_hooks(&self) -> Rc<dyn SessionHooks> {
        self.session_hooks.borrow().clone()
    }

    pub fn get_bot_control(&self) -> Option<Rc<dyn BotControl>> {
        self.bot_control.borrow().clone()
    }

    pub fn select_card(&self, user_id: i64, magic_id: i64) {
        if let Some(visualizer) = self.get_card_select_visualizer() {
            visualizer.select_card(self, user_id, magic_id);
        }
    }

    pub fn unselect_card(&self, user_id: i64, magic_id: i64) {
        if let Some(visualizer) = self.get_card_select_visualizer() {
            visualizer.unselect_card(self, user_id, magic_id);
        }
    }

    // ---- configuration (session setup, before the first frame) ----

    pub fn set_hooks(&self, hooks: Rc<dyn GameContextHooks>) {
        *self.hooks.borrow_mut() = hooks;
    }

    pub fn set_observer(&self, observer: Option<Rc<dyn GameObjectObserver>>) {
        *self.observer.borrow_mut() = observer;
    }

    /// `setObjectsInfoDtoBuilder`: the builder `init` would create, for a context that is never
    /// bound to a session. It is also the object observer.
    pub fn set_objects_info_dto_builder(&self, builder: Rc<ObjectsInfoDtoBuilder>) {
        self.set_observer(Some(builder.clone()));
        *self.objects_info_dto_builder.borrow_mut() = Some(builder);
    }

    /// Replaces the RNG every random draw of this session goes through.
    pub fn set_rng(&self, rng: Box<dyn RandomGenerator>) {
        *self.rng.borrow_mut() = rng;
    }

    pub fn set_physics(&self, physics: Rc<dyn Physics>) {
        *self.physics.borrow_mut() = physics;
    }

    pub fn set_terrain(&self, terrain: &'static Terrain) {
        self.terrain.set(terrain);
    }

    /// `setObjectInitializer`: runs after every successful `start` (Java's `objectInitializer`).
    pub fn set_object_initializer(&self, initializer: Option<ObjectInitializer>) {
        *self.object_initializer.borrow_mut() = initializer;
    }

    // ---- getters ----

    /// The session RNG. Take it for one call at a time (`ctx.rng().next_double()`); never keep
    /// the guard across a call into an object, a component or the context.
    pub fn rng(&self) -> RefMut<'_, Box<dyn RandomGenerator>> {
        self.rng.borrow_mut()
    }

    pub fn set_card_hover(&self, user_id: i64, hovering: bool) {
        if user_id <= 0
            || !self.get_session_object().is_some_and(|session| {
                session.get_session_type()
                    == crate::game::domain::session_type::SessionType::Practice
                    && session.get_user_side(user_id).is_some()
            })
        {
            return;
        }

        let mut leases = self.card_hover_leases.borrow_mut();
        if hovering {
            // 포커스가 끊겨 호버 종료 메시지가 도착하지 않아도 정지를 해제한다.
            leases.insert(user_id, Instant::now() + Duration::from_secs(2));
        } else {
            leases.remove(&user_id);
        }
    }

    pub(crate) fn has_active_card_hover(&self, now: Instant) -> bool {
        self.card_hover_leases
            .borrow()
            .values()
            .any(|deadline| *deadline > now)
    }

    pub(crate) fn update_practice_pause(&self, now: Instant) -> bool {
        let mut leases = self.card_hover_leases.borrow_mut();
        if self.get_result_checker().check_result() {
            leases.clear();
        }
        leases.retain(|_, deadline| *deadline > now);
        let paused = !leases.is_empty();
        self.get_game_timer().set_paused(paused);
        paused
    }

    pub fn get_game_timer(&self) -> Ref<'_, GameTimer> {
        self.game_timer.borrow()
    }

    pub fn game_timer_mut(&self) -> RefMut<'_, GameTimer> {
        self.game_timer.borrow_mut()
    }

    pub fn get_game_session_data(&self) -> &GameSessionData {
        &self.game_session_data
    }

    pub fn get_parameters(&self) -> &Parameters {
        &self.parameters
    }

    pub fn get_physics(&self) -> Rc<dyn Physics> {
        self.physics.borrow().clone()
    }

    pub fn prefab_provider(&self) -> &Arc<PrefabProvider> {
        &self.prefab_provider
    }

    pub fn get_frame_num(&self) -> i32 {
        self.frame_num.get()
    }

    pub fn set_frame_num(&self, frame_num: i32) {
        self.frame_num.set(frame_num);
    }

    pub fn increment_frame_num(&self) {
        self.frame_num.set(self.frame_num.get() + 1);
    }

    pub fn get_tick_rate(&self) -> i32 {
        self.tick_rate.get()
    }

    pub fn set_tick_rate(&self, tick_rate: i32) -> Result<(), InvalidTickRate> {
        let tick_rate = game_tick_properties::validate(tick_rate)?;
        self.tick_rate.set(tick_rate);
        self.delta_time.set(1.0 / tick_rate as f32);
        Ok(())
    }

    pub fn get_delta_time(&self) -> f32 {
        self.delta_time.get()
    }

    /// The loop sets the measured frame length here before every frame; tests set a fixed value.
    pub fn set_delta_time(&self, delta_time: f32) {
        self.delta_time.set(delta_time);
    }

    pub fn get_terrain(&self) -> &'static Terrain {
        self.terrain.get()
    }

    // ---- hooks ----

    fn hooks(&self) -> Rc<dyn GameContextHooks> {
        self.hooks.borrow().clone()
    }

    fn observer(&self) -> Option<Rc<dyn GameObjectObserver>> {
        self.observer.borrow().clone()
    }

    pub fn initialize_prefab(&self, game_object: &GameObjectRef) -> bool {
        self.hooks().initialize_prefab(self, game_object)
    }

    pub fn suppresses_death_fields(&self) -> bool {
        self.hooks().suppresses_death_fields()
    }

    pub fn on_object_initialization_failed(&self, game_object: &GameObjectRef, error: &str) {
        self.hooks()
            .on_object_initialization_failed(game_object, error);
    }

    // ---- objects ----

    /// `getActiveGameObjects()`: a snapshot of the objects that are initialized and not destroyed.
    pub fn get_active_game_objects(&self) -> Vec<GameObjectRef> {
        self.game_session_data
            .game_objects_ref()
            .iter()
            .filter(|game_object| game_object.is_active())
            .cloned()
            .collect()
    }

    /// `getGameObjects()`: a snapshot of the live list.
    pub fn get_game_objects(&self) -> Vec<GameObjectRef> {
        self.game_session_data.game_objects_snapshot()
    }

    pub fn find_player_game_object(&self, master: Master) -> Option<GameObjectRef> {
        self.game_session_data
            .game_objects_ref()
            .iter()
            .filter(|game_object| game_object.is_active())
            .find(|game_object| {
                game_object.get_type() == PrefabType::Player && game_object.get_master() == master
            })
            .cloned()
    }

    /// `findPlayerGameObject(long userId)`: the player object of that user's side.
    pub fn find_player_game_object_by_user(&self, user_id: i64) -> Option<GameObjectRef> {
        let side = self.get_session_object()?.get_user_side(user_id)?;
        self.find_player_game_object(side)
    }

    pub fn update_game_object(&self, game_object: &GameObjectRef) {
        if let Some(observer) = self.observer() {
            observer.update_game_object(game_object);
        }
    }

    /// `createGameObject`, with the core of `ObjectsInfoDtoBuilder.createGameObject`: queue the
    /// object, start it and run the object initializer. One object that cannot initialize (a
    /// missing parameter row, a bad prefab) must not end the whole match: drop that object, tell
    /// the client nothing about it, and go on.
    pub fn create_game_object(&self, game_object: &GameObjectRef) {
        self.create_game_object_with_start(game_object, |object| object.start());
    }

    pub(crate) fn create_game_object_with_start(
        &self,
        game_object: &GameObjectRef,
        start: impl FnOnce(&GameObjectRef),
    ) {
        self.hooks().before_create_game_object(self);
        self.add_game_object(game_object.clone());
        let started = catch_unwind(AssertUnwindSafe(|| {
            start(game_object);
            self.initialize_created_object(game_object);
        }));
        if let Err(payload) = started {
            let message = panic_message(payload.as_ref());
            error!(
                "[GameObject] start failed, object dropped; id: {}, type: {:?}, master: {:?}: {}",
                game_object.get_id(),
                game_object.get_type(),
                game_object.get_master(),
                message
            );
            game_object.set_status(Status::Destroyed);
            self.on_object_initialization_failed(game_object, &message);
            return;
        }
        if let Some(observer) = self.observer() {
            observer.create_game_object(game_object);
        }
    }

    pub fn initialize_created_object(&self, game_object: &GameObjectRef) {
        let initializer = self.object_initializer.borrow().clone();
        if let Some(initializer) = initializer {
            initializer(game_object);
        }
    }

    pub fn add_game_object(&self, game_object: GameObjectRef) {
        self.game_session_data.add_game_object(game_object);
    }

    /// Spawns an object (`new GameObject(master, type, position, context)`).
    pub fn spawn(
        &self,
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> GameObjectRef {
        GameObject::new(master, prefab_type, position, self)
    }

    pub fn overlap_sphere_all_of(&self, object: &GameObject, distance: f32) -> Vec<GameObjectRef> {
        self.get_physics().overlap_sphere_all_of(object, distance)
    }

    pub fn overlap_sphere_all(&self, position: Vector3, distance: f32) -> Vec<GameObjectRef> {
        self.get_physics().overlap_sphere_all(position, distance)
    }

    pub fn raycast_all(
        &self,
        origin: Vector3,
        direction: Vector3,
        max_distance: f32,
    ) -> Vec<crate::game::util::raycast_hit::RaycastHit> {
        self.get_physics()
            .raycast_all(origin, direction, max_distance)
    }

    // ---- events ----

    /// `addEvent`. Java collects `GameEventDto`s; the port keeps one list per event type so the
    /// core does not depend on the DTO crate: `ctx.add_event(GameEventDto::hit(1, 2))`.
    pub fn add_event<E: 'static>(&self, event: E) {
        let mut events = self.events.borrow_mut();
        events
            .entry(TypeId::of::<E>())
            .or_insert_with(|| Box::new(Vec::<E>::new()))
            .downcast_mut::<Vec<E>>()
            .expect("event lists are keyed by their element type")
            .push(event);
    }

    /// drains the events of type `E` collected since the last frame
    pub fn drain_events<E: 'static>(&self) -> Vec<E> {
        let mut events = self.events.borrow_mut();
        events
            .get_mut(&TypeId::of::<E>())
            .and_then(|list| list.downcast_mut::<Vec<E>>())
            .map(std::mem::take)
            .unwrap_or_default()
    }

    // ---- actions ----

    /// Threads other than the loop thread never mutate game state directly. They queue what they
    /// want done here, and the loop runs it between frames, so a cast can never interleave with
    /// an update(). Returns false when the queue is full and the action was dropped.
    pub fn submit_action(
        &self,
        name: impl Into<String>,
        action: impl FnOnce(&GameContext) + Send + 'static,
    ) -> bool {
        self.action_queue.submit(name, action)
    }

    /// The `Send` handle other threads submit through.
    pub fn action_sender(&self) -> GameActionSender<GameContext> {
        GameActionSender::new(self.action_queue.clone())
    }

    /// Called by the loop thread only, at the top of every frame.
    pub fn drain_actions(&self) {
        self.action_queue.drain(self);
    }

    pub fn pending_action_count(&self) -> usize {
        self.action_queue.size()
    }

    // ---- session services ----

    /// Registers a session service (Java's other `GameContext` fields), replacing any earlier
    /// one of the same type.
    pub fn insert_service<T: 'static>(&self, service: Rc<T>) {
        self.services
            .borrow_mut()
            .insert(TypeId::of::<T>(), service as Rc<dyn Any>);
    }

    pub fn service<T: 'static>(&self) -> Option<Rc<T>> {
        let service = self.services.borrow().get(&TypeId::of::<T>()).cloned()?;
        service.downcast::<T>().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct HitEvent(i32, i32);

    #[test]
    fn drains_events_once_so_they_are_not_resent_every_frame() {
        let context = GameContext::for_test();
        context.add_event(HitEvent(1, 2));

        assert_eq!(context.drain_events::<HitEvent>(), [HitEvent(1, 2)]);
        assert!(context.drain_events::<HitEvent>().is_empty());
    }

    #[test]
    fn set_tick_rate_sets_one_nominal_frame() {
        let context = GameContext::for_test();
        context.set_tick_rate(60).unwrap();
        assert_eq!(context.get_delta_time(), 1.0 / 60.0);
        assert_eq!(context.set_tick_rate(0), Err(InvalidTickRate(0)));
        assert_eq!(context.get_tick_rate(), 60);
    }

    #[test]
    fn an_object_that_fails_to_start_is_dropped() {
        let context =
            GameContext::for_test_with(Parameters::empty(), Arc::new(PrefabProvider::new()));
        context.set_hooks(Rc::new(DefaultHooks));

        let object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::new(1.0, 0.0, 1.0),
            &context,
        );

        assert!(object.is_destroyed());
    }

    #[test]
    fn queued_actions_run_on_drain_with_the_context() {
        let context = GameContext::for_test();
        let sender = context.action_sender();
        std::thread::spawn(move || {
            sender.submit("frame", |context: &GameContext| {
                context.increment_frame_num()
            });
        })
        .join()
        .unwrap();

        assert_eq!(context.get_frame_num(), 0);
        context.drain_actions();
        assert_eq!(context.get_frame_num(), 1);
    }

    #[test]
    fn services_are_found_by_type() {
        struct Navigation(i32);
        let context = GameContext::for_test();
        assert!(context.service::<Navigation>().is_none());
        context.insert_service(Rc::new(Navigation(3)));
        assert_eq!(context.service::<Navigation>().unwrap().0, 3);
    }

    #[test]
    fn queued_projections_reach_the_frame_once_in_emission_order() {
        use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
        use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;

        let context = GameContext::for_test();
        let shot = |name: &str| ProjectileDto {
            r#type: name.to_string(),
            start: ProjectileTarget::Position(PositionProjectileTarget {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            end: ProjectileTarget::Position(PositionProjectileTarget {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            }),
            duration: 0.2,
            width: 0.0,
        };
        context.add_event(shot("first"));
        context.add_event(shot("second"));

        let types: Vec<String> = context
            .get_objects_info_dto()
            .projectile
            .into_iter()
            .map(|projectile| projectile.r#type)
            .collect();

        assert_eq!(types, ["first", "second"]);
        assert!(context.get_objects_info_dto().projectile.is_empty());
    }

    #[test]
    fn find_player_game_object_takes_the_active_player_of_that_side() {
        let context = GameContext::for_test();
        let player = context.spawn(Master::RightPlayer, PrefabType::Player, Vector3::ZERO);
        context
            .get_game_session_data()
            .push_game_object(player.clone());

        let found = context
            .find_player_game_object(Master::RightPlayer)
            .unwrap();
        assert!(Rc::ptr_eq(&found, &player));
        assert!(
            context
                .find_player_game_object(Master::LeftPlayer)
                .is_none()
        );
    }
}
