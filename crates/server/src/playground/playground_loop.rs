//! Port of `J/playground/PlaygroundLoop.java`.
//!
//! Java's `PlaygroundLoop extends WordOnlineLoop` and overrides `init`, `beforeResultCheck`,
//! `hasTimeLimit` and `handleGameEnd`, which the port's [`WordOnlineLoopHooks`] carries, so
//! [`PlaygroundLoop`] is those hooks. Java's other members are read by HTTP threads (the
//! controller, the subscription guard) while the loop thread ticks; the context is `!Send`, so
//! they live on [`PlaygroundState`], the loop's thread-safe face, which the loop registers in the
//! [`PlaygroundRegistry`] when it initializes. Commands still run on the loop thread: they go
//! through the context's action queue and answer over a channel.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use ac_protocol::playground::playground_reply::PlaygroundReply;
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::dto::Master;
use ac_sim::game::dto::frame_message::{FrameMessage, PlaygroundEndedDto};
use ac_sim::game::service::game_action_queue::GameActionSender;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::game_loop::{GameLoop, GameLoopHandle, LastSnapshot, OnTerminated};
use ac_sim::game::service::result_checker::{ResultChecker, ResultCheckerBase};
use ac_sim::game::service::word_online_loop::{WordOnlineLoop, WordOnlineLoopHooks};
use ac_sim::game::util::panics::panic_message;
use tokio::sync::oneshot;

use super::playground_configuration::PlaygroundClock;
use super::playground_immunity::PlaygroundImmunity;
use super::playground_registry::PlaygroundRegistry;
use crate::exception::global_exception_handler::AppError;

pub const PLAYER_HP: i32 = 99_999_999;
pub const LIFETIME: Duration = Duration::from_secs(300);
/// `CompletableFuture.orTimeout(3, SECONDS)` on every command.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

pub const EXPIRED_OR_CLOSED: &str = "Playground expired or closed.";
pub const QUEUE_FULL: &str = "Command queue is full.";
const COMMAND_FAILED: &str = "Command failed.";

/// What the loop factory needs to give a `Playground` session its loop. `None` in the factory when
/// `PLAYGROUND_ENABLED` is false, as Java's `@ConditionalOnProperty` leaves no `PlaygroundLoop`
/// bean.
pub struct PlaygroundLoops {
    registry: Arc<PlaygroundRegistry>,
    clock: Arc<dyn PlaygroundClock>,
}

impl PlaygroundLoops {
    pub fn new(registry: Arc<PlaygroundRegistry>, clock: Arc<dyn PlaygroundClock>) -> Self {
        Self { registry, clock }
    }

    pub fn registry(&self) -> &Arc<PlaygroundRegistry> {
        &self.registry
    }

    pub fn clock(&self) -> &Arc<dyn PlaygroundClock> {
        &self.clock
    }

    /// The hooks of one playground session's `WordOnlineLoop`.
    pub fn new_loop(&self) -> PlaygroundLoop {
        PlaygroundLoop::new(self.registry.clone(), self.clock.clone())
    }
}

/// The loop's members other threads read: Java's `PlaygroundLoop` fields and the methods the
/// controller, the service and the subscription guard call.
pub struct PlaygroundState {
    session_object: Arc<SessionObject>,
    handle: Arc<GameLoopHandle>,
    actions: GameActionSender<GameContext>,
    clock: Arc<dyn PlaygroundClock>,
    expires_at: SystemTime,
    left_immune: AtomicBool,
    right_immune: AtomicBool,
    ended: AtomicBool,
}

impl std::fmt::Debug for PlaygroundState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaygroundState")
            .field("session_id", &self.session_id())
            .field("expires_at", &self.expires_at)
            .field("ended", &self.ended.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

impl PlaygroundState {
    pub fn session_id(&self) -> &str {
        self.session_object.get_session_id()
    }

    pub fn session_object(&self) -> &Arc<SessionObject> {
        &self.session_object
    }

    pub fn handle(&self) -> &Arc<GameLoopHandle> {
        &self.handle
    }

    pub fn get_expires_at(&self) -> SystemTime {
        self.expires_at
    }

    pub fn is_expired(&self) -> bool {
        // `!clock.instant().isBefore(expiresAt)`
        self.clock.instant() >= self.expires_at
    }

    pub fn accepts_commands(&self) -> bool {
        !self.ended.load(Ordering::Acquire) && self.handle.is_running() && !self.is_expired()
    }

    pub fn is_immune(&self, side: Master) -> bool {
        match side {
            Master::LeftPlayer => self.left_immune.load(Ordering::Acquire),
            Master::RightPlayer => self.right_immune.load(Ordering::Acquire),
            Master::None => false,
        }
    }

    /// `setImmune`; `Err` is Java's `IllegalArgumentException`.
    pub fn set_immune(&self, side: Master, enabled: bool) -> Result<PlaygroundReply, String> {
        match side {
            Master::LeftPlayer => self.left_immune.store(enabled, Ordering::Release),
            Master::RightPlayer => self.right_immune.store(enabled, Ordering::Release),
            Master::None => return Err("Select LeftPlayer or RightPlayer.".to_string()),
        }
        Ok(self.reply(
            true,
            &format!(
                "Damage immunity {}",
                if enabled { "enabled." } else { "disabled." }
            ),
        ))
    }

    /// `clear(side)`: discards the side's objects, live and queued, without death effects. Loop
    /// thread only.
    pub fn clear(&self, game_context: &GameContext, side: Master) -> PlaygroundReply {
        let data = game_context.get_game_session_data();
        let mut candidates = data.game_objects_snapshot();
        candidates.extend(data.game_objects_to_add_snapshot());
        let mut removed = 0;
        for object in &candidates {
            if Self::should_clear(object, side) {
                object.discard();
                removed += 1;
            }
        }
        data.game_objects()
            .borrow_mut()
            .retain(|object| !Self::should_clear(object, side));
        for object in data.take_game_objects_to_add() {
            if !Self::should_clear(&object, side) {
                data.add_game_object(object);
            }
        }
        self.reply(true, &format!("Removed {removed} objects."))
    }

    pub fn should_clear(object: &GameObject, side: Master) -> bool {
        object.get_type() != PrefabType::Player
            && object.get_type() != PrefabType::Wall
            && matches!(
                object.get_master(),
                Master::LeftPlayer | Master::RightPlayer
            )
            && (side == Master::None || object.get_master() == side)
    }

    /// The first half of Java's `command`: queues `action` on the loop and returns where its reply
    /// arrives. Dropping the receiver is Java's cancelled (or timed out) future: an action still
    /// queued then does nothing when the loop reaches it.
    pub fn submit_command(
        self: &Arc<Self>,
        name: &str,
        action: impl FnOnce(&GameContext) -> Result<PlaygroundReply, String> + Send + 'static,
    ) -> oneshot::Receiver<PlaygroundReply> {
        let (sender, receiver) = oneshot::channel();
        if !self.accepts_commands() {
            let _ = sender.send(self.reply(false, EXPIRED_OR_CLOSED));
            return receiver;
        }
        let slot = Arc::new(Mutex::new(Some(sender)));
        let queued_slot = slot.clone();
        let state = self.clone();
        let submitted = self
            .actions
            .submit(name, move |game_context: &GameContext| {
                let Some(sender) = take(&queued_slot) else {
                    return;
                };
                // A timed-out HTTP request must not cast later when a stalled loop resumes.
                if sender.is_closed() {
                    return;
                }
                if !state.accepts_commands() {
                    let _ = sender.send(state.reply(false, EXPIRED_OR_CLOSED));
                    return;
                }
                let reply = match catch_unwind(AssertUnwindSafe(|| action(game_context))) {
                    Ok(Ok(reply)) => reply,
                    Ok(Err(message)) => state.reply(false, &message),
                    Err(payload) => {
                        let message = panic_message(payload.as_ref());
                        state.reply(
                            false,
                            if message.is_empty() {
                                COMMAND_FAILED
                            } else {
                                &message
                            },
                        )
                    }
                };
                let _ = sender.send(reply);
            });
        if !submitted {
            if let Some(sender) = take(&slot) {
                let _ = sender.send(self.reply(false, QUEUE_FULL));
            }
        }
        receiver
    }

    /// `command(name, action)` with its three second timeout. A timeout or a reply that never
    /// comes (the loop ended with the command still queued) is Java's `TimeoutException`, which the
    /// catch-all exception handler answers with 500.
    pub async fn command(
        self: &Arc<Self>,
        name: &str,
        action: impl FnOnce(&GameContext) -> Result<PlaygroundReply, String> + Send + 'static,
    ) -> Result<PlaygroundReply, AppError> {
        let receiver = self.submit_command(name, action);
        match tokio::time::timeout(COMMAND_TIMEOUT, receiver).await {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(_)) | Err(_) => Err(AppError::internal(format!(
                "java.util.concurrent.TimeoutException: playground command {name}"
            ))),
        }
    }

    pub fn reply(&self, success: bool, message: &str) -> PlaygroundReply {
        PlaygroundReply {
            success,
            message: Some(message.to_string()),
            left_immune: self.left_immune.load(Ordering::Acquire),
            right_immune: self.right_immune.load(Ordering::Acquire),
        }
    }

    /// Tells the owner why the playground ended, then closes the loop, even when the message
    /// fails.
    pub fn end(&self, reason: &str) {
        if self.ended.swap(true, Ordering::AcqRel) {
            return;
        }
        let sent = catch_unwind(AssertUnwindSafe(|| {
            self.session_object.send_frame_info(
                self.session_object.get_left_user_id(),
                FrameMessage::PlaygroundEnded(&PlaygroundEndedDto::new(reason)),
            );
        }));
        self.handle.close();
        if let Err(payload) = sent {
            resume_unwind(payload);
        }
    }
}

fn take<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// The hooks of a playground session's `WordOnlineLoop`.
pub struct PlaygroundLoop {
    registry: Arc<PlaygroundRegistry>,
    clock: Arc<dyn PlaygroundClock>,
    state: Option<Arc<PlaygroundState>>,
}

impl PlaygroundLoop {
    pub fn new(registry: Arc<PlaygroundRegistry>, clock: Arc<dyn PlaygroundClock>) -> Self {
        Self {
            registry,
            clock,
            state: None,
        }
    }

    /// Set by `init`.
    pub fn state(&self) -> Option<&Arc<PlaygroundState>> {
        self.state.as_ref()
    }

    fn initialize_object(object: &GameObjectRef, state: &Arc<PlaygroundState>) {
        if object.get_type() == PrefabType::Player {
            if let Some(mob) = object.get_component::<dyn Mob>() {
                mob.override_max_hp(PLAYER_HP);
            }
            let context = object.get_game_context();
            if let Some(player_data) = context
                .get_game_session_data()
                .get_player_data(object.get_master())
            {
                player_data.borrow_mut().hp = PLAYER_HP;
            }
        } else if matches!(
            object.get_master(),
            Master::LeftPlayer | Master::RightPlayer
        ) {
            object.add_component(PlaygroundImmunity::new(object, state.clone()));
            object.flush_components();
        }
    }
}

impl WordOnlineLoopHooks for PlaygroundLoop {
    fn init(
        &mut self,
        game_loop: &mut GameLoop,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
    ) {
        let game_context = game_loop.get_game_context().clone();
        let state = Arc::new(PlaygroundState {
            session_object: session_object.clone(),
            handle: game_loop.handle().clone(),
            actions: game_context.action_sender(),
            clock: self.clock.clone(),
            expires_at: self.clock.instant() + LIFETIME,
            left_immune: AtomicBool::new(false),
            right_immune: AtomicBool::new(false),
            ended: AtomicBool::new(false),
        });
        let initializer_state = state.clone();
        game_context.set_object_initializer(Some(Rc::new(move |object: &GameObjectRef| {
            Self::initialize_object(object, &initializer_state)
        })));
        WordOnlineLoop::default_init(game_loop, session_object.clone(), on_terminated);
        session_object.close_ping_checker();
        // LIFETIME is positive, so the override cannot be refused.
        let _ = game_context
            .game_timer_mut()
            .override_duration(LIFETIME.as_millis() as i64);
        game_context.set_result_checker(Rc::new(PlaygroundResultChecker::new(session_object)));
        // The snapshot endpoint reads the loop's last snapshot through a queued action.
        let last_snapshot: Rc<LastSnapshot> = game_loop.last_snapshot().clone();
        game_context.insert_service(last_snapshot);
        self.registry.register(state.clone());
        self.state = Some(state);
    }

    fn before_result_check(&mut self, _game_context: &GameContext) {
        if let Some(state) = &self.state {
            if state.is_expired() {
                state.end("EXPIRED");
            }
        }
    }

    fn has_time_limit(&self) -> bool {
        false
    }

    fn handle_game_end(&mut self, game_loop: &mut GameLoop) {
        match &self.state {
            Some(state) => state.end("FAILED"),
            None => game_loop.close(),
        }
    }
}

impl Drop for PlaygroundLoop {
    fn drop(&mut self) {
        if let Some(state) = &self.state {
            self.registry.remove(state);
        }
    }
}

/// Java's anonymous `ResultChecker` subclass: a playground never ends on a result.
struct PlaygroundResultChecker {
    base: ResultCheckerBase,
}

impl PlaygroundResultChecker {
    fn new(session_object: Arc<SessionObject>) -> Self {
        Self {
            base: ResultCheckerBase::new(session_object),
        }
    }
}

impl ResultChecker for PlaygroundResultChecker {
    fn base(&self) -> &ResultCheckerBase {
        &self.base
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn set_loser(&self, _loser: Master) {}

    fn check_result(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    //! `PlaygroundLoopTest`, against a real context with a test mob prefab instead of mocks.

    use std::cell::Cell;
    use std::sync::atomic::AtomicBool;

    use ac_sim::game::domain::attack_info::AttackInfo;
    use ac_sim::game::domain::magic::element_type::ElementType;
    use ac_sim::game::domain::object::component::component::{Component, ComponentBase};
    use ac_sim::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use ac_sim::game::domain::object::prefab::implement::misc::wall_prefab_initializer::WallPrefabInitializer;
    use ac_sim::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
    use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use ac_sim::game::domain::object::vector3::Vector3;
    use ac_sim::game::domain::parameters::Parameters;
    use ac_sim::game::domain::session_object::{FrameSink, SessionConfig};
    use ac_sim::game::domain::session_type::SessionType;
    use ac_sim::game::service::session_hooks::NoSessionHooks;

    use super::*;

    const START: Duration = Duration::from_secs(1_791_244_800); // 2026-10-06T00:00:00Z

    #[derive(Default)]
    struct Sink {
        sent: Mutex<Vec<(String, serde_json::Value)>>,
        fail: AtomicBool,
    }

    impl FrameSink for Sink {
        fn convert_and_send(&self, destination: &str, message: FrameMessage<'_>) {
            if self.fail.load(Ordering::SeqCst) {
                panic!("broker unavailable");
            }
            self.sent.lock().unwrap().push((
                destination.to_string(),
                serde_json::to_value(message).unwrap(),
            ));
        }
    }

    struct MovableClock(Mutex<SystemTime>);

    impl MovableClock {
        fn advance(&self, by: Duration) {
            let mut now = self.0.lock().unwrap();
            *now += by;
        }
    }

    impl PlaygroundClock for MovableClock {
        fn instant(&self) -> SystemTime {
            *self.0.lock().unwrap()
        }
    }

    /// Java's `TestMob(object, 100, 0)` added by every prefab of this type.
    struct TestMobPrefab(PrefabType);

    impl PrefabInitializer for TestMobPrefab {
        fn prefab_type(&self) -> PrefabType {
            self.0
        }

        fn initialize(&self, game_object: &GameObjectRef) {
            game_object.add_component_immediately(DummyMob::new(game_object, 100));
        }
    }

    struct DestroyListener {
        base: ComponentBase,
        destroyed: Rc<Cell<bool>>,
    }

    impl Component for DestroyListener {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        fn on_destroy(&self) {
            self.destroyed.set(true);
        }
    }

    struct Fixture {
        context: Rc<GameContext>,
        hooks: PlaygroundLoop,
        state: Arc<PlaygroundState>,
        clock: Arc<MovableClock>,
        sink: Arc<Sink>,
        registry: Arc<PlaygroundRegistry>,
        _base: GameLoop,
    }

    fn fixture() -> Fixture {
        let mut provider = PrefabProvider::new();
        ac_sim::game::domain::object::prefab::implement::terrain::register(&mut provider);
        provider.register("wall_prefab", Arc::new(WallPrefabInitializer));
        for prefab_type in [PrefabType::Player, PrefabType::ZapMouse] {
            provider.register(
                prefab_type.get_bean_name(),
                Arc::new(TestMobPrefab(prefab_type)),
            );
        }
        let context = GameContext::for_test_with(Parameters::empty(), Arc::new(provider));
        let sink = Arc::new(Sink::default());
        let mut config = SessionConfig::new("playground-test", 123, -1);
        config.session_type = SessionType::Playground;
        let session = SessionObject::new(config, sink.clone());
        let clock = Arc::new(MovableClock(Mutex::new(SystemTime::UNIX_EPOCH + START)));
        let registry = PlaygroundRegistry::new();
        let handle = GameLoopHandle::new();
        let mut base = GameLoop::new(handle.clone(), context.clone(), Rc::new(NoSessionHooks));
        let mut hooks = PlaygroundLoop::new(registry.clone(), clock.clone());
        hooks.init(&mut base, session, None);
        // what is_running() answers once the loop thread ticks
        handle.mark_running();
        // the players and the wall join the live list, as the first frame does
        let data = context.get_game_session_data();
        for object in data.take_game_objects_to_add() {
            data.push_game_object(object);
        }
        let state = registry.get("playground-test").unwrap();
        Fixture {
            context,
            hooks,
            state,
            clock,
            sink,
            registry,
            _base: base,
        }
    }

    impl Fixture {
        fn unit(&self, side: Master) -> GameObjectRef {
            self.context
                .spawn(side, PrefabType::ZapMouse, Vector3::new(5.0, 0.0, 5.0))
        }

        fn mob(object: &GameObject) -> Rc<dyn Mob> {
            object.get_component::<dyn Mob>().unwrap()
        }

        fn live(&self) -> Vec<GameObjectRef> {
            self.context.get_game_session_data().game_objects_snapshot()
        }

        fn pending(&self) -> Vec<GameObjectRef> {
            self.context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
        }
    }

    fn contains(objects: &[GameObjectRef], object: &GameObjectRef) -> bool {
        objects
            .iter()
            .any(|candidate| Rc::ptr_eq(candidate, object))
    }

    #[test]
    fn expires_at_exactly_300_seconds_without_subscribers_or_frames() {
        let mut f = fixture();
        assert_eq!(
            f.state.get_expires_at(),
            SystemTime::UNIX_EPOCH + START + Duration::from_secs(300)
        );
        f.clock.advance(Duration::from_secs(299));
        assert!(f.state.accepts_commands());
        f.hooks.before_result_check(&f.context.clone());
        assert!(!f.state.handle().is_stop_requested());

        f.clock.advance(Duration::from_secs(1));
        f.hooks.before_result_check(&f.context.clone());
        assert!(f.state.handle().is_stop_requested());
        let sent = f.sink.sent.lock().unwrap().clone();
        assert_eq!(
            sent,
            vec![(
                "/game/playground-test/frameInfos/123".to_string(),
                serde_json::json!({"type": "playgroundEnded", "reason": "EXPIRED"})
            )]
        );
        assert!(!f.state.accepts_commands());
    }

    #[test]
    fn commands_run_on_the_loop_and_expired_queued_commands_do_nothing() {
        let f = fixture();
        let applied = Arc::new(AtomicBool::new(false));
        let (flag, state) = (applied.clone(), f.state.clone());
        let mut reply = f.state.submit_command("cast", move |_| {
            flag.store(true, Ordering::SeqCst);
            Ok(state.reply(true, "cast"))
        });
        assert!(!applied.load(Ordering::SeqCst));
        f.clock.advance(Duration::from_secs(300));
        f.context.drain_actions();
        let reply = reply.try_recv().unwrap();
        assert!(!reply.success);
        assert_eq!(reply.message.as_deref(), Some(EXPIRED_OR_CLOSED));
        assert!(!applied.load(Ordering::SeqCst));
    }

    #[test]
    fn commands_answer_with_their_reply_or_the_failure_message() {
        let f = fixture();
        let state = f.state.clone();
        let mut ok = f.state.submit_command("immunity", move |_| {
            state.set_immune(Master::LeftPlayer, true)
        });
        let mut refused = f.state.submit_command("refused", |_| {
            Err("Select LeftPlayer or RightPlayer.".into())
        });
        let mut panicked = f
            .state
            .submit_command("panicked", |_| panic!("magic failed"));
        f.context.drain_actions();
        let ok = ok.try_recv().unwrap();
        assert!(ok.success && ok.left_immune && !ok.right_immune);
        assert_eq!(ok.message.as_deref(), Some("Damage immunity enabled."));
        let refused = refused.try_recv().unwrap();
        assert!(!refused.success && refused.left_immune);
        assert_eq!(
            refused.message.as_deref(),
            Some("Select LeftPlayer or RightPlayer.")
        );
        assert_eq!(
            panicked.try_recv().unwrap().message.as_deref(),
            Some("magic failed")
        );
    }

    #[test]
    fn a_closed_playground_refuses_commands_without_queueing_them() {
        let f = fixture();
        f.state.end("CLOSED");
        let mut reply = f.state.submit_command("cast", |_| unreachable!());
        assert_eq!(f.context.pending_action_count(), 0);
        assert_eq!(
            reply.try_recv().unwrap().message.as_deref(),
            Some(EXPIRED_OR_CLOSED)
        );
    }

    #[test]
    fn closes_even_when_end_notification_fails() {
        let f = fixture();
        f.sink.fail.store(true, Ordering::SeqCst);
        let ended = catch_unwind(AssertUnwindSafe(|| f.state.end("CLOSED")));
        assert!(ended.is_err());
        assert!(f.state.handle().is_stop_requested());
        assert!(!f.state.accepts_commands());
    }

    #[test]
    fn canceled_http_command_does_not_run_later() {
        let f = fixture();
        let applied = Arc::new(AtomicBool::new(false));
        let (flag, state) = (applied.clone(), f.state.clone());
        let reply = f.state.submit_command("cast", move |_| {
            flag.store(true, Ordering::SeqCst);
            Ok(state.reply(true, "cast"))
        });
        drop(reply);
        f.context.drain_actions();
        assert!(!applied.load(Ordering::SeqCst));
    }

    #[test]
    fn player_maximum_and_current_hp_are_overridden_without_enabling_results() {
        let f = fixture();
        let player = f
            .context
            .find_player_game_object(Master::LeftPlayer)
            .unwrap();
        let mob = Fixture::mob(&player);
        assert_eq!(mob.get_hp(), PLAYER_HP);
        assert_eq!(mob.get_max_hp(), PLAYER_HP);
        assert_eq!(
            f.context
                .get_game_session_data()
                .left_player_data
                .borrow()
                .hp,
            PLAYER_HP
        );
        let results = f.context.get_result_checker();
        results.set_loser(Master::LeftPlayer);
        assert!(!results.check_result());
        assert_eq!(results.get_loser(), None);
    }

    #[test]
    fn faction_immunity_covers_existing_future_and_converted_units_and_allows_healing() {
        let f = fixture();
        let first = f.unit(Master::LeftPlayer);
        f.state.set_immune(Master::LeftPlayer, true).unwrap();
        let future = f.unit(Master::LeftPlayer);
        Fixture::mob(&first).apply_damage(AttackInfo::new(25, ElementType::None));
        Fixture::mob(&future).on_damaged(AttackInfo::new(25, ElementType::None));
        assert_eq!(Fixture::mob(&first).get_hp(), 100);
        assert_eq!(Fixture::mob(&future).get_hp(), 100);
        future.set_master(Master::RightPlayer);
        Fixture::mob(&future).apply_damage(AttackInfo::new(25, ElementType::None));
        assert_eq!(Fixture::mob(&future).get_hp(), 75);
        Fixture::mob(&future).apply_damage(AttackInfo::new(-10, ElementType::None));
        assert_eq!(Fixture::mob(&future).get_hp(), 85);
        f.state.set_immune(Master::LeftPlayer, false).unwrap();
        Fixture::mob(&first).apply_damage(AttackInfo::new(25, ElementType::None));
        assert_eq!(Fixture::mob(&first).get_hp(), 75);
        assert!(f.state.set_immune(Master::None, true).is_err());
    }

    #[test]
    fn clear_purges_active_and_pending_faction_objects_preserving_players_walls_and_enemy_creates()
    {
        let f = fixture();
        let data = f.context.get_game_session_data();
        let ally = f.unit(Master::LeftPlayer);
        let enemy = f.unit(Master::RightPlayer);
        for object in data.take_game_objects_to_add() {
            data.push_game_object(object);
        }
        let pending_ally = f.unit(Master::LeftPlayer);
        let pending_enemy = f.unit(Master::RightPlayer);
        let players_and_wall: Vec<GameObjectRef> = f
            .live()
            .into_iter()
            .filter(|object| matches!(object.get_type(), PrefabType::Player | PrefabType::Wall))
            .collect();
        assert_eq!(players_and_wall.len(), 3);

        let reply = f.state.clear(&f.context, Master::LeftPlayer);
        assert_eq!(reply.message.as_deref(), Some("Removed 2 objects."));
        let live = f.live();
        assert_eq!(live.len(), 4);
        assert!(contains(&live, &enemy) && !contains(&live, &ally));
        assert!(
            players_and_wall
                .iter()
                .all(|object| contains(&live, object))
        );
        let pending = f.pending();
        assert_eq!(pending.len(), 1);
        assert!(Rc::ptr_eq(&pending[0], &pending_enemy));
        assert!(ally.is_destroyed());
        assert!(pending_ally.is_destroyed());

        f.state.clear(&f.context, Master::None);
        assert_eq!(f.live().len(), 3);
        assert!(f.pending().is_empty());
    }

    #[test]
    fn clear_does_not_execute_destruction_or_combat_death_callbacks() {
        let f = fixture();
        let object = f.unit(Master::LeftPlayer);
        let destroyed = Rc::new(Cell::new(false));
        object.add_component(Rc::new(DestroyListener {
            base: ComponentBase::new(&object),
            destroyed: destroyed.clone(),
        }));
        object.flush_components();
        f.state.clear(&f.context, Master::None);
        assert!(!destroyed.get());
        assert!(object.get_all_components().is_empty());
    }

    #[test]
    fn the_registry_entry_goes_away_with_the_loop() {
        let f = fixture();
        assert_eq!(f.registry.len(), 1);
        drop(f.hooks);
        assert!(f.registry.is_empty());
    }
}
