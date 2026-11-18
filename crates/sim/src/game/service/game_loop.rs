//! Port of `J/game/service/GameLoop.java`.
//!
//! Java's abstract `GameLoop` is split in three:
//!
//! - [`GameLoopHandle`] is what other threads see of a loop (`is_running`, `awaitStart`,
//!   `close`, `lastFrameEndMillis`, the frame rate, the interrupt). It is `Send + Sync` and shared
//!   as `Arc`; the session registry, the lobby readiness check and the watchdog keep it.
//! - [`GameLoop`] is the state every loop shares on the loop thread (the session, the context,
//!   the end-of-game services, the last snapshot), with Java's concrete methods.
//! - [`GameLoopBody`] is what a subclass provides: `update()` and, optionally, `handleGameEnd()`.
//!   [`run_loop`] is Java's `run()`, driving any body.
//!
//! One OS thread drives one session: the server crate spawns it ([`spawn_loop_thread`]) and builds
//! the context and the loop on that thread, because the context is `!Send`.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tracing::{error, info, warn};

use super::game_context::GameContext;
use super::mmr_service::{RatingRef, compute_match_result};
use super::session_hooks::{GameEndPersistence, RatedMatch, SessionHooks};
use crate::game::config::game_config::{LEFT_PLAYER_POSITION, RIGHT_PLAYER_POSITION};
use crate::game::domain::map::terrain::Terrain;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::session_object::{LoopLink, SessionObject, SpectatorSubscriptionRegistry};
use crate::game::domain::session_type::SessionType;
use crate::game::dto::Master;
use crate::game::dto::frame::snapshot_object_dto::SnapshotObjectDto;
use crate::game::dto::frame::snapshot_response_dto::SnapshotResponseDto;
use crate::game::dto::result::result_mmr_dto::ResultMmrDto;
use crate::game::dto::result::result_type::ResultType;
use crate::game::util::panics::panic_message;
use crate::game::util::snapshot_mapper;

// Frame counts stored in the database before the tick rate became a session setting
// (bot_personas.reaction_interval_frames, the FrameNumGte trigger value) count 20-FPS frames.
// They are read as that many twentieths of a second, whatever the session's own rate.
pub const LEGACY_TICK_RATE: i32 = 20;
pub const LEGACY_FRAME_SECONDS: f32 = 1.0 / LEGACY_TICK_RATE as f32;

// SyncFrameDataSystem replaces the frame message with a full snapshot every half second of game
// time, and on the very first frame so the client learns the tick rate before anything else. The
// loop builds the snapshot for it, so both sides read the period from here rather than from two
// literals that can drift apart.
pub const SYNC_INTERVAL_SECONDS: f32 = 0.5;

pub fn sync_interval_frames(tick_rate: i32) -> i32 {
    // Math.round(float): floor(x + 0.5)
    let frames = (SYNC_INTERVAL_SECONDS * tick_rate as f32 + 0.5).floor() as i32;
    frames.max(1)
}

pub fn is_sync_frame(frame_num: i32, tick_rate: i32) -> bool {
    frame_num == 1 || frame_num % sync_interval_frames(tick_rate) == 0
}

fn current_time_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

const CREATED: u8 = 0;
const RUNNING: u8 = 1;
const TERMINATED: u8 = 2;

/// The thread-safe face of a loop.
///
/// The admin room list, the lobby readiness check and the bot scheduler all read
/// [`is_running`](Self::is_running), so it has to mean "the loop thread is ticking" rather than
/// "a loop object exists". RUNNING is set from inside the loop thread and cleared when it leaves
/// the loop however it leaves, so neither the window before the thread starts nor a frame that
/// panics can leave a session advertising itself as alive.
#[derive(Debug)]
pub struct GameLoopHandle {
    state: AtomicU8,
    stop_requested: AtomicBool,
    started: Mutex<bool>,
    start_signal: Condvar,
    // The thread ticking this loop, captured on entry so the watchdog can wake a stalled loop.
    loop_thread: Mutex<Option<Thread>>,
    interrupted: AtomicBool,
    // Written by the loop thread once per completed frame and read by monitoring threads. The
    // frame rate cannot serve that purpose: it holds the last completed frame's duration, so a
    // loop thread that died mid-frame keeps reporting a plausible fps forever. The age of this
    // timestamp is the one signal that keeps moving when the loop does not.
    last_frame_end_millis: AtomicI64,
    delta_time_bits: AtomicU32,
    frame_num: AtomicI32,
}

impl Default for GameLoopHandle {
    fn default() -> Self {
        Self {
            state: AtomicU8::new(CREATED),
            stop_requested: AtomicBool::new(false),
            started: Mutex::new(false),
            start_signal: Condvar::new(),
            loop_thread: Mutex::new(None),
            interrupted: AtomicBool::new(false),
            last_frame_end_millis: AtomicI64::new(current_time_millis()),
            delta_time_bits: AtomicU32::new(0f32.to_bits()),
            frame_num: AtomicI32::new(0),
        }
    }
}

impl GameLoopHandle {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn is_running(&self) -> bool {
        self.state.load(Ordering::Acquire) == RUNNING
    }

    pub fn is_terminated(&self) -> bool {
        self.state.load(Ordering::Acquire) == TERMINATED
    }

    /// Lets the creator wait for the first tick instead of reporting a session ready the moment
    /// the object exists. Returns false on timeout or when the loop already ended; the caller
    /// decides whether that is fatal.
    pub fn await_start(&self, timeout: Duration) -> bool {
        let started = self
            .started
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (started, _) = self
            .start_signal
            .wait_timeout_while(started, timeout, |started| !*started)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *started && self.is_running()
    }

    pub fn close(&self) {
        self.stop_requested.store(true, Ordering::Release);
    }

    pub fn is_stop_requested(&self) -> bool {
        self.stop_requested.load(Ordering::Acquire)
    }

    /// Best effort: wakes a loop thread waiting for its next frame. It cannot break a runaway
    /// frame - callers must not assume the thread actually stops.
    pub fn interrupt_loop_thread(&self) {
        let thread = self
            .loop_thread
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(thread) = thread {
            self.interrupted.store(true, Ordering::Release);
            thread.unpark();
        }
    }

    /// The name of the loop thread, while it runs. Java's watchdog records the thread's stack
    /// trace; a Rust thread cannot read another thread's stack, so this is what it can name.
    pub fn loop_thread_name(&self) -> Option<String> {
        if !self.is_running() {
            return None;
        }
        self.loop_thread
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|thread| thread.name().unwrap_or("unnamed").to_string())
    }

    pub fn get_last_frame_end_millis(&self) -> i64 {
        self.last_frame_end_millis.load(Ordering::Acquire)
    }

    /// The measured length of the last completed frame, in seconds; 0 before the first frame.
    pub fn get_delta_time(&self) -> f32 {
        f32::from_bits(self.delta_time_bits.load(Ordering::Acquire))
    }

    /// `1 / deltaTime`, 0 before the first frame (Java's `SessionObject.toString`).
    pub fn current_fps(&self) -> f64 {
        let delta_time = self.get_delta_time();
        if delta_time > 0.0 {
            1.0 / delta_time as f64
        } else {
            0.0
        }
    }

    pub fn get_frame_num(&self) -> i32 {
        self.frame_num.load(Ordering::Acquire)
    }

    fn count_down(&self) {
        let mut started = self
            .started
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *started = true;
        self.start_signal.notify_all();
    }

    /// Called by the loop thread on entry. Tests that drive frames by hand call it to stand in for
    /// a ticking loop.
    pub fn mark_running(&self) {
        *self
            .loop_thread
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(thread::current());
        self.state.store(RUNNING, Ordering::Release);
        self.count_down();
    }

    /// Ends the loop's life: no longer running, and anyone waiting for the start is released.
    pub fn mark_terminated(&self) {
        self.state.store(TERMINATED, Ordering::Release);
        self.count_down();
    }

    fn record_frame(&self, delta_time: f32, frame_num: i32) {
        self.delta_time_bits
            .store(delta_time.to_bits(), Ordering::Release);
        self.frame_num.store(frame_num, Ordering::Release);
        self.last_frame_end_millis
            .store(current_time_millis(), Ordering::Release);
    }

    /// Waits until `deadline` or until the loop thread is interrupted.
    fn sleep_until(&self, deadline: Instant) {
        loop {
            let now = Instant::now();
            if now >= deadline || self.interrupted.swap(false, Ordering::AcqRel) {
                return;
            }
            thread::park_timeout(deadline - now);
        }
    }
}

/// How the loop advances game time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoopTiming {
    /// Production: sleep to the next frame's deadline and measure `deltaTime`.
    RealTime,
    /// Tests: no sleep, and every frame advances by this many seconds.
    FixedStep(f32),
}

/// Runs once when the loop ends, however it ends (Java's `onTerminated`).
pub type OnTerminated = Box<dyn FnOnce()>;

/// The last snapshot of every object. Built only on sync frames: nothing else reads it.
#[derive(Debug, Default)]
pub struct LastSnapshot {
    objects: RefCell<Rc<Vec<SnapshotObjectDto>>>,
    frame_num: Cell<i32>,
}

impl LastSnapshot {
    /// `buildSnapshot()`.
    pub fn build(&self, game_context: &GameContext) {
        let objects: Vec<SnapshotObjectDto> = game_context
            .get_game_objects()
            .iter()
            .map(|game_object| snapshot_mapper::to_dto(game_object))
            .collect();
        *self.objects.borrow_mut() = Rc::new(objects);
        self.frame_num.set(game_context.get_frame_num());
    }

    pub fn get_last_snapshot_objects(&self) -> Rc<Vec<SnapshotObjectDto>> {
        self.objects.borrow().clone()
    }

    pub fn get_last_snapshot_frame_num(&self) -> i32 {
        self.frame_num.get()
    }

    /// `getLastSnapshot(userId)`: the snapshot with that user's hand.
    pub fn get_last_snapshot(
        &self,
        game_context: &GameContext,
        user_id: i64,
    ) -> SnapshotResponseDto {
        let session_data = game_context.get_game_session_data();
        let cards = match game_context.get_session_object() {
            Some(session) if session.get_left_user_id() == user_id => {
                session_data.left_player_data.borrow().cards.clone()
            }
            Some(session) if session.get_right_user_id() == user_id => {
                session_data.right_player_data.borrow().cards.clone()
            }
            _ => Vec::new(),
        };
        SnapshotResponseDto {
            frame: self.frame_num.get(),
            objects: self.objects.borrow().as_ref().clone(),
            my_cards: cards,
        }
    }
}

/// The loop-thread state every loop shares (Java's `GameLoop` fields and concrete methods).
pub struct GameLoop {
    handle: Arc<GameLoopHandle>,
    session_object: Option<Arc<SessionObject>>,
    // Spectator subscriptions are counted for the whole server, so the registry is a singleton
    // the loop hands to its session.
    spectator_subscription_registry: Option<Arc<dyn SpectatorSubscriptionRegistry>>,
    on_terminated: Option<OnTerminated>,
    session_hooks: Rc<dyn SessionHooks>,
    // Both sides' ratings as the session started, read while the session is created. A player is
    // in one session at a time, so they are still the stored ratings when the match ends, and the
    // result needs no query on the loop thread.
    left_rating_at_start: Option<RatingRef>,
    right_rating_at_start: Option<RatingRef>,
    game_context: Rc<GameContext>,
    last_snapshot: Rc<LastSnapshot>,
    timing: LoopTiming,
}

impl GameLoop {
    /// The loop of `game_context`. The hooks are also put on the context, where the input
    /// handler and the bot setup read them.
    pub fn new(
        handle: Arc<GameLoopHandle>,
        game_context: Rc<GameContext>,
        session_hooks: Rc<dyn SessionHooks>,
    ) -> Self {
        game_context.set_session_hooks(session_hooks.clone());
        Self {
            handle,
            session_object: None,
            spectator_subscription_registry: None,
            on_terminated: None,
            session_hooks,
            left_rating_at_start: None,
            right_rating_at_start: None,
            game_context,
            last_snapshot: Rc::new(LastSnapshot::default()),
            timing: LoopTiming::RealTime,
        }
    }

    pub fn handle(&self) -> &Arc<GameLoopHandle> {
        &self.handle
    }

    pub fn get_game_context(&self) -> &Rc<GameContext> {
        &self.game_context
    }

    pub fn session_hooks(&self) -> &Rc<dyn SessionHooks> {
        &self.session_hooks
    }

    pub fn get_session_object(&self) -> Option<&Arc<SessionObject>> {
        self.session_object.as_ref()
    }

    /// Java tests assign the public `sessionObject` field directly.
    pub fn set_session_object(&mut self, session_object: Arc<SessionObject>) {
        self.session_object = Some(session_object);
    }

    pub fn set_spectator_subscription_registry(
        &mut self,
        registry: Option<Arc<dyn SpectatorSubscriptionRegistry>>,
    ) {
        self.spectator_subscription_registry = registry;
    }

    pub fn set_timing(&mut self, timing: LoopTiming) {
        self.timing = timing;
    }

    pub fn last_snapshot(&self) -> &Rc<LastSnapshot> {
        &self.last_snapshot
    }

    pub fn is_running(&self) -> bool {
        self.handle.is_running()
    }

    pub fn close(&self) {
        self.handle.close();
    }

    pub fn init(
        &mut self,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
    ) {
        self.initialize_loop(session_object.clone(), on_terminated, true);
        // A playground session never reaches a rating and must not read one. The session creator
        // usually read both ratings already; the hook is the fallback for one that did not.
        if session_object.get_session_type() != SessionType::Playground {
            let rating_at_start = |participant_id: i64| {
                session_object
                    .get_rating_at_start(participant_id)
                    .unwrap_or_else(|| self.session_hooks.resolve_rating_ref(participant_id))
            };
            let left = rating_at_start(session_object.get_left_user_id());
            let right = rating_at_start(session_object.get_right_user_id());
            self.left_rating_at_start = Some(left);
            self.right_rating_at_start = Some(right);
        }
    }

    pub fn initialize_loop(
        &mut self,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
        create_right_player: bool,
    ) {
        let game_context = self.game_context.clone();
        session_object.set_game_loop(LoopLink {
            handle: self.handle.clone(),
            actions: game_context.action_sender(),
        });
        self.session_object = Some(session_object.clone());
        self.on_terminated = on_terminated;
        // Every loop, PVP and PVE alike, reaches this method, so this is the one place the
        // session learns how to tell whether a spectator is listening.
        session_object
            .set_spectator_subscription_registry(self.spectator_subscription_registry.clone());

        GameObject::new(
            Master::LeftPlayer,
            PrefabType::Player,
            LEFT_PLAYER_POSITION,
            &game_context,
        );
        if create_right_player {
            GameObject::new(
                Master::RightPlayer,
                PrefabType::Player,
                RIGHT_PLAYER_POSITION,
                &game_context,
            );
        }
        GameObject::new(Master::None, PrefabType::Wall, Vector3::ZERO, &game_context);

        // The loop does not choose the map: the session already holds the one the creation
        // response told the client. The terrain is set before the cells are spawned so that
        // nothing asks for it while it is still empty.
        let map = session_object.get_map();
        game_context.set_terrain(map.terrain());
        self.spawn_terrain(map.terrain());
        info!(
            "[Map] session={} type={:?} map={}",
            session_object.get_session_id(),
            session_object.get_session_type(),
            map.name()
        );
    }

    // The client draws what it is told, so the map reaches it as one object per cell.
    fn spawn_terrain(&self, terrain: &Terrain) {
        for cell in terrain.water_cells() {
            GameObject::new(
                Master::None,
                PrefabType::RiverWater,
                cell.center(),
                &self.game_context,
            );
        }
        for cell in terrain.bridge_cells() {
            GameObject::new(
                Master::None,
                PrefabType::RiverBridge,
                cell.center(),
                &self.game_context,
            );
        }
    }

    /// Java's `GameLoop.handleGameEnd()`: rates the match in memory, tells both players the
    /// result, hands the rating save and `markOnline` to the teardown executor and stops the loop.
    pub fn handle_game_end(&mut self) {
        let result_checker = self.game_context.get_result_checker();
        let loser = result_checker.get_loser();
        let session_object = self
            .session_object
            .clone()
            .unwrap_or_else(|| panic!("the match ended before the loop had a session"));

        let left_id = session_object.get_left_user_id();
        let right_id = session_object.get_right_user_id();
        let outcome_left = match loser {
            Some(Master::LeftPlayer) => ResultType::Lose,
            Some(Master::RightPlayer) => ResultType::Win,
            _ => ResultType::Draw,
        };

        // Read now only when init did not run, which is a loop built by hand.
        let left = self
            .left_rating_at_start
            .unwrap_or_else(|| self.session_hooks.resolve_rating_ref(left_id));
        let right = self
            .right_rating_at_start
            .unwrap_or_else(|| self.session_hooks.resolve_rating_ref(right_id));

        let rated = matches!(
            session_object.get_session_type(),
            SessionType::PVP | SessionType::Practice
        );
        let mmr_dto = if rated {
            compute_match_result(
                &left,
                &right,
                outcome_left,
                session_object.get_session_type() == SessionType::PVP,
            )
        } else {
            ResultMmrDto {
                last_left_mmr: left.rating,
                last_right_mmr: right.rating,
                new_left_mmr: left.rating,
                new_right_mmr: right.rating,
            }
        };
        // The result goes out before anything is written: the player sees the numbers that are
        // about to be stored, not the ones that have been.
        result_checker.broadcast_result(mmr_dto);

        self.session_hooks
            .persist_after_game_end(GameEndPersistence {
                rated_match: rated.then_some(RatedMatch {
                    left,
                    right,
                    result: mmr_dto,
                }),
                mark_online: vec![left_id, right_id],
            });

        // Loop end
        self.close();
    }

    /// Builds the snapshot. Only called on sync frames: nothing else reads the result.
    pub fn build_snapshot(&self) {
        self.last_snapshot.build(&self.game_context);
    }

    pub fn get_last_snapshot(&self, user_id: i64) -> SnapshotResponseDto {
        self.last_snapshot
            .get_last_snapshot(&self.game_context, user_id)
    }
}

/// What a concrete loop provides (Java's subclasses of `GameLoop`).
pub trait GameLoopBody {
    fn game_loop(&self) -> &GameLoop;
    fn game_loop_mut(&mut self) -> &mut GameLoop;

    /// One frame.
    fn update(&mut self);

    fn handle_game_end(&mut self) {
        self.game_loop_mut().handle_game_end();
    }
}

/// `GameLoop.run()`: drives `body` on the current thread until it is closed or a frame fails.
pub fn run_loop(body: &mut dyn GameLoopBody) {
    let handle = body.game_loop().handle.clone();
    let outcome = catch_unwind(AssertUnwindSafe(|| run_frames(body, &handle)));
    if let Err(payload) = outcome {
        error!(
            "[ERROR] loop thread failed: {}",
            panic_message(payload.as_ref())
        );
    }

    // Whatever ended the loop, the session must stop advertising itself as alive.
    handle.mark_terminated();

    if let Some(on_terminated) = body.game_loop_mut().on_terminated.take() {
        if let Err(payload) = catch_unwind(AssertUnwindSafe(on_terminated)) {
            warn!("onTerminated failed: {}", panic_message(payload.as_ref()));
        }
    }
}

fn run_frames(body: &mut dyn GameLoopBody, handle: &GameLoopHandle) {
    let game_context = body.game_loop().game_context.clone();
    let timing = body.game_loop().timing;
    // Nanoseconds, not 1000 / tickRate milliseconds: integer milliseconds turn 60 into 16 ms,
    // which is 62.5 frames a second.
    let frame_duration = Duration::from_nanos(1_000_000_000 / game_context.get_tick_rate() as u64);

    handle.mark_running();

    let mut frame_start = Instant::now();
    let mut next_frame_start = frame_start + frame_duration;
    while !handle.is_stop_requested() {
        // Every write to game state happens on this thread. update() runs GameActionSystem first,
        // applying the input, bot and ping actions other threads queued since the last frame, and
        // nothing else mutates game state, so no lock is taken here or anywhere below.
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| body.update())) {
            error!("[ERROR] {}", panic_message(payload.as_ref()));
            finalize_after_failure(body, handle, &game_context);
            break;
        }

        let delta_time = match timing {
            LoopTiming::RealTime => {
                // Sleeping until a deadline rather than for the frame length minus the work keeps
                // the average rate exact: what a sleep oversleeps comes off the next frame's sleep
                // instead of adding up.
                handle.sleep_until(next_frame_start);
                let now = Instant::now();
                // deltaTime stays the measured length of this frame rather than a fixed step,
                // and is never zero so a timer that divides by it or waits on it always moves.
                let elapsed_nanos = (now - frame_start).as_nanos().max(1);
                let delta_time = elapsed_nanos as f32 / 1_000_000_000f32;
                frame_start = now;
                // A loop that fell more than a frame behind starts a new schedule from now
                // instead of running frames back to back to catch up; deltaTime already carries
                // the delay.
                next_frame_start = (next_frame_start + frame_duration).max(now);
                delta_time
            }
            LoopTiming::FixedStep(delta_time) => delta_time,
        };
        game_context.set_delta_time(delta_time);
        handle.record_frame(delta_time, game_context.get_frame_num());
    }
}

// A crashed frame must still deliver a result and release both users from the in-game state.
// handle_game_end() calls close(), so an unset stop request means the match was not ended yet.
fn finalize_after_failure(
    body: &mut dyn GameLoopBody,
    handle: &GameLoopHandle,
    game_context: &GameContext,
) {
    if handle.is_stop_requested() {
        return;
    }
    let finalized = catch_unwind(AssertUnwindSafe(|| {
        game_context.get_result_checker().end_after_failure();
        body.handle_game_end();
    }));
    if let Err(payload) = finalized {
        error!(
            "failed to finalize match after loop failure: {}",
            panic_message(payload.as_ref())
        );
    }
}

/// Spawns the session's loop thread. `build` runs on the new thread and returns the loop to
/// drive: it creates the context there (the context is `!Send`), builds the loop on `handle`, and
/// calls its `init`. A panic in `build` ends the thread with the handle terminated, so a creator
/// waiting in `await_start` is released with `false`.
pub fn spawn_loop_thread<F>(
    name: String,
    handle: Arc<GameLoopHandle>,
    build: F,
) -> std::io::Result<JoinHandle<()>>
where
    F: FnOnce() -> Box<dyn GameLoopBody> + Send + 'static,
{
    thread::Builder::new()
        .name(name)
        .spawn(move || match catch_unwind(AssertUnwindSafe(build)) {
            Ok(mut body) => run_loop(body.as_mut()),
            Err(payload) => {
                error!(
                    "[Session] loop setup failed: {}",
                    panic_message(payload.as_ref())
                );
                handle.mark_terminated();
            }
        })
}

#[cfg(test)]
mod tests {
    //! `GameLoopTest`, `GameLoopFailureEndTest`, `GameLoopMapTest` and
    //! `GameLoopSpectatorWiringTest`.

    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::game::domain::map::game_map::GameMap;
    use crate::game::domain::session_object::SessionConfig;
    use crate::game::domain::session_object::test_support::{RecordingSink, SwitchableRegistry};
    use crate::game::service::session_hooks::NoSessionHooks;
    use crate::game::service::session_hooks::test_support::RecordingHooks;

    const TIMEOUT: Duration = Duration::from_secs(5);

    struct ClosureLoop {
        base: GameLoop,
        body: Box<dyn FnMut(&mut GameLoop)>,
    }

    impl GameLoopBody for ClosureLoop {
        fn game_loop(&self) -> &GameLoop {
            &self.base
        }
        fn game_loop_mut(&mut self) -> &mut GameLoop {
            &mut self.base
        }
        fn update(&mut self) {
            self.base.get_game_context().increment_frame_num();
            (self.body)(&mut self.base);
        }
    }

    fn loop_that(
        handle: Arc<GameLoopHandle>,
        hooks: Rc<dyn SessionHooks>,
        body: impl FnMut(&mut GameLoop) + 'static,
    ) -> ClosureLoop {
        let context = GameContext::for_test();
        context.set_tick_rate(20).unwrap();
        ClosureLoop {
            base: GameLoop::new(handle, context, hooks),
            body: Box::new(body),
        }
    }

    fn spawn(handle: &Arc<GameLoopHandle>, body: fn(&mut GameLoop)) -> JoinHandle<()> {
        let thread_handle = handle.clone();
        spawn_loop_thread("test-loop".into(), handle.clone(), move || {
            Box::new(loop_that(thread_handle, Rc::new(NoSessionHooks), body))
        })
        .unwrap()
    }

    // ---- GameLoopTest ----

    #[test]
    fn is_not_running_until_the_thread_ticks() {
        let handle = GameLoopHandle::new();
        let _loop = loop_that(handle.clone(), Rc::new(NoSessionHooks), |_| {});

        assert!(!handle.is_running());
        assert!(!handle.await_start(Duration::from_millis(100)));
    }

    #[test]
    fn reports_running_once_started_and_stops_reporting_after_close() {
        let handle = GameLoopHandle::new();
        let thread = spawn(&handle, |_| {});

        assert!(handle.await_start(TIMEOUT));
        assert!(handle.is_running());
        // The fps is measured from finished frames; closing before the second one ends leaves it
        // at zero on a loaded test machine.
        let deadline = std::time::Instant::now() + TIMEOUT;
        while handle.get_frame_num() < 2 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }

        handle.close();
        thread.join().unwrap();

        assert!(!handle.is_running());
        assert!(handle.current_fps() > 0.0);
    }

    #[test]
    fn stops_reporting_running_when_the_frame_panics() {
        let handle = GameLoopHandle::new();
        let thread = spawn(&handle, |_| panic!("frame blew the stack"));

        thread.join().unwrap();

        assert!(!handle.is_running());
        assert!(handle.is_terminated());
    }

    #[test]
    fn await_start_returns_false_once_the_loop_has_already_terminated() {
        let handle = GameLoopHandle::new();
        handle.close();
        let thread = spawn(&handle, |_| {});
        thread.join().unwrap();

        assert!(!handle.await_start(Duration::from_millis(100)));
    }

    #[test]
    fn a_setup_panic_releases_the_creator() {
        let handle = GameLoopHandle::new();
        let thread = spawn_loop_thread("test-loop".into(), handle.clone(), || {
            panic!("no parameters")
        })
        .unwrap();
        thread.join().unwrap();
        assert!(!handle.await_start(Duration::from_millis(100)));
    }

    #[test]
    fn interrupt_wakes_a_loop_waiting_for_its_next_frame() {
        let handle = GameLoopHandle::new();
        let thread_handle = handle.clone();
        let thread = spawn_loop_thread("test-loop".into(), handle.clone(), move || {
            let context = GameContext::for_test();
            // one frame a second, so only the interrupt can end the wait quickly
            context.set_tick_rate(1).unwrap();
            let body = ClosureLoop {
                base: GameLoop::new(thread_handle, context, Rc::new(NoSessionHooks)),
                body: Box::new(|_| {}),
            };
            Box::new(body)
        })
        .unwrap();
        assert!(handle.await_start(TIMEOUT));
        let started = Instant::now();
        handle.close();
        handle.interrupt_loop_thread();
        thread.join().unwrap();
        assert!(started.elapsed() < Duration::from_millis(900));
    }

    #[test]
    fn on_terminated_runs_once_the_loop_ends() {
        let ran = Rc::new(Cell::new(false));
        let handle = GameLoopHandle::new();
        let mut body = loop_that(handle.clone(), Rc::new(NoSessionHooks), |game_loop| {
            game_loop.close()
        });
        body.base.set_timing(LoopTiming::FixedStep(0.05));
        let flag = ran.clone();
        body.base.on_terminated = Some(Box::new(move || flag.set(true)));

        run_loop(&mut body);

        assert!(ran.get());
        assert_eq!(body.base.game_context.get_frame_num(), 1);
        assert_eq!(handle.get_delta_time(), 0.05);
    }

    // ---- GameLoopFailureEndTest ----

    fn failing_loop(
        hooks: Rc<RecordingHooks>,
        sink: Arc<RecordingSink>,
        before_panic: fn(&mut GameLoop),
    ) -> ClosureLoop {
        let handle = GameLoopHandle::new();
        let mut body = loop_that(handle, hooks, move |game_loop| {
            before_panic(game_loop);
            panic!("boom");
        });
        body.base.set_timing(LoopTiming::FixedStep(0.05));
        let session = SessionObject::new(SessionConfig::new("s", 1, 2), sink);
        body.base.game_context.init(session.clone());
        body.base.set_session_object(session);
        body
    }

    #[test]
    fn broadcasts_result_and_marks_both_users_online_when_update_panics() {
        let hooks = Rc::new(RecordingHooks::default());
        let sink = Arc::new(RecordingSink::default());
        let mut body = failing_loop(hooks.clone(), sink.clone(), |_| {});

        run_loop(&mut body);

        assert_eq!(sink.count_of_type("result"), 2);
        assert_eq!(hooks.marked_online(), [1, 2]);
        assert_eq!(hooks.rated_matches().len(), 1);
        assert_eq!(
            body.base.game_context.get_result_checker().get_end_reason(),
            Some("LOOP_FAILURE")
        );
    }

    #[test]
    fn keeps_a_decided_result_when_a_later_update_panics() {
        let mut body = failing_loop(
            Rc::new(RecordingHooks::default()),
            Arc::new(RecordingSink::default()),
            |game_loop| game_loop.game_context.set_loser(Master::RightPlayer),
        );

        run_loop(&mut body);

        let checker = body.base.game_context.get_result_checker();
        assert_eq!(checker.get_loser(), Some(Master::RightPlayer));
        assert_eq!(checker.get_end_reason(), None);
    }

    #[test]
    fn does_not_end_twice_when_the_frame_panics_after_the_game_already_ended() {
        let hooks = Rc::new(RecordingHooks::default());
        let sink = Arc::new(RecordingSink::default());
        let mut body = failing_loop(hooks.clone(), sink.clone(), GameLoop::handle_game_end);

        run_loop(&mut body);

        assert_eq!(sink.count_of_type("result"), 2);
        assert_eq!(hooks.marked_online(), [1, 2]);
    }

    // ---- GameLoopGameEndTest ----

    fn initialized_loop(
        hooks: Rc<RecordingHooks>,
        sink: Arc<RecordingSink>,
        session_type: SessionType,
    ) -> GameLoop {
        initialized_loop_against(hooks, sink, session_type, 22)
    }

    fn initialized_loop_against(
        hooks: Rc<RecordingHooks>,
        sink: Arc<RecordingSink>,
        session_type: SessionType,
        right_id: i64,
    ) -> GameLoop {
        let context = GameContext::for_test();
        let mut game_loop = GameLoop::new(GameLoopHandle::new(), context.clone(), hooks);
        let mut config = SessionConfig::new("session-1", 11, right_id);
        config.session_type = session_type;
        let session = SessionObject::new(config, sink);
        context.init(session.clone());
        game_loop.init(session, None);
        game_loop
    }

    #[test]
    fn reads_both_ratings_at_init_and_none_at_match_end() {
        let hooks = Rc::new(RecordingHooks::default());
        let mut game_loop = initialized_loop(
            hooks.clone(),
            Arc::new(RecordingSink::default()),
            SessionType::PVP,
        );
        assert_eq!(*hooks.resolved.borrow(), [11, 22]);

        game_loop.game_context.set_loser(Master::RightPlayer);
        game_loop.handle_game_end();

        assert_eq!(*hooks.resolved.borrow(), [11, 22]);
    }

    #[test]
    fn broadcasts_the_computed_result_before_anything_is_stored() {
        let hooks = Rc::new(RecordingHooks::default());
        let sink = Arc::new(RecordingSink::default());
        *hooks.sink.borrow_mut() = Some(sink.clone());
        let mut game_loop = initialized_loop(hooks.clone(), sink.clone(), SessionType::PVP);

        game_loop.game_context.set_loser(Master::RightPlayer);
        game_loop.handle_game_end();

        assert_eq!(sink.count_of_type("result"), 2);
        assert_eq!(*hooks.results_sent_before_persist.borrow(), [2]);
        let rated = hooks.rated_matches();
        assert_eq!(rated.len(), 1);
        // equal ratings of 1000: the winner gains 10 and the loser drops 10
        assert_eq!(
            (rated[0].result.new_left_mmr, rated[0].result.new_right_mmr),
            (1010, 990)
        );
        let results = sink.sent_to("/game/session-1/frameInfos/11");
        assert_eq!(results[0]["newLeftPlayerMmr"], 1010);
        assert_eq!(hooks.marked_online(), [11, 22]);
    }

    // A ranked match the lobby filled with a bot rates the human as well; practice does not.
    #[test]
    fn a_pvp_match_against_a_bot_moves_the_human_rating() {
        let hooks = Rc::new(RecordingHooks::default());
        let mut game_loop = initialized_loop_against(
            hooks.clone(),
            Arc::new(RecordingSink::default()),
            SessionType::PVP,
            -7,
        );

        game_loop.game_context.set_loser(Master::RightPlayer);
        game_loop.handle_game_end();

        let rated = hooks.rated_matches();
        assert_eq!(
            (rated[0].result.new_left_mmr, rated[0].result.new_right_mmr),
            (1010, 990)
        );
    }

    #[test]
    fn a_practice_match_against_a_bot_keeps_the_human_rating() {
        let hooks = Rc::new(RecordingHooks::default());
        let mut game_loop = initialized_loop_against(
            hooks.clone(),
            Arc::new(RecordingSink::default()),
            SessionType::Practice,
            -7,
        );

        game_loop.game_context.set_loser(Master::RightPlayer);
        game_loop.handle_game_end();

        let rated = hooks.rated_matches();
        assert_eq!(
            (rated[0].result.new_left_mmr, rated[0].result.new_right_mmr),
            (1000, 990)
        );
    }

    #[test]
    fn a_session_that_is_not_rated_sends_the_starting_ratings_and_stores_no_rating() {
        let hooks = Rc::new(RecordingHooks::default());
        let sink = Arc::new(RecordingSink::default());
        let mut game_loop = initialized_loop(hooks.clone(), sink.clone(), SessionType::PVE);

        game_loop.game_context.set_loser(Master::RightPlayer);
        game_loop.handle_game_end();

        assert!(hooks.rated_matches().is_empty());
        assert_eq!(hooks.marked_online(), [11, 22]);
        let results = sink.sent_to("/game/session-1/frameInfos/11");
        assert_eq!(results[0]["newLeftPlayerMmr"], 1000);
    }

    #[test]
    fn a_playground_session_does_not_read_a_rating() {
        let hooks = Rc::new(RecordingHooks::default());
        let _game_loop = initialized_loop(
            hooks.clone(),
            Arc::new(RecordingSink::default()),
            SessionType::Playground,
        );
        assert!(hooks.resolved.borrow().is_empty());
    }

    // ---- GameLoopMapTest ----

    fn start(map: GameMap, session_type: SessionType) -> Rc<GameContext> {
        let context = GameContext::for_test();
        let mut game_loop = GameLoop::new(
            GameLoopHandle::new(),
            context.clone(),
            Rc::new(NoSessionHooks),
        );
        let mut config = SessionConfig::new("session-1", 11, 22);
        config.session_type = session_type;
        config.map = map;
        let session = SessionObject::new(config, Arc::new(RecordingSink::default()));
        context.init(session.clone());
        game_loop.init(session, None);
        context
    }

    fn of_type(context: &GameContext, prefab_type: PrefabType) -> Vec<Vector3> {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .iter()
            .filter(|object| object.get_type() == prefab_type)
            .inspect(|object| assert_eq!(object.get_master(), Master::None))
            .map(|object| object.get_position())
            .collect()
    }

    fn sorted(mut positions: Vec<Vector3>) -> Vec<(i32, i32)> {
        let mut keys: Vec<(i32, i32)> = positions
            .drain(..)
            .map(|p| ((p.x * 10.0) as i32, (p.z * 10.0) as i32))
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn a_river_match_spawns_eight_water_and_twelve_bridge_objects_at_the_cell_centers() {
        let context = start(GameMap::River, SessionType::PVP);

        let water = of_type(&context, PrefabType::RiverWater);
        let bridges = of_type(&context, PrefabType::RiverBridge);
        assert_eq!(water.len(), 8);
        assert_eq!(bridges.len(), 12);
        let river = Terrain::river_layout();
        assert_eq!(
            sorted(water.clone()),
            sorted(
                river
                    .water_cells()
                    .iter()
                    .map(|cell| cell.center())
                    .collect()
            )
        );
        assert_eq!(
            sorted(bridges.clone()),
            sorted(
                river
                    .bridge_cells()
                    .iter()
                    .map(|cell| cell.center())
                    .collect()
            )
        );
        assert!(water.contains(&Vector3::new(8.5, 0.0, 0.5)));
        assert!(water.contains(&Vector3::new(9.5, 0.0, 9.5)));
        assert!(!water.contains(&Vector3::new(8.5, 0.0, 2.5)));
        assert!(bridges.contains(&Vector3::new(8.5, 0.0, 2.5)));
        assert!(std::ptr::eq(context.get_terrain(), river));
    }

    #[test]
    fn a_grassland_match_spawns_no_terrain_objects() {
        let context = start(GameMap::Grassland, SessionType::PVP);

        assert!(of_type(&context, PrefabType::RiverWater).is_empty());
        assert!(of_type(&context, PrefabType::RiverBridge).is_empty());
        assert_eq!(of_type(&context, PrefabType::Wall).len(), 1);
        assert!(std::ptr::eq(context.get_terrain(), Terrain::none()));
    }

    #[test]
    fn every_pve_map_kind_spawns_no_terrain_objects() {
        for map in [
            GameMap::Grassland,
            GameMap::Fortress,
            GameMap::Gate,
            GameMap::Forest,
        ] {
            let context = start(map, SessionType::PVE);
            assert!(
                of_type(&context, PrefabType::RiverWater).is_empty(),
                "{map:?}"
            );
            assert!(
                of_type(&context, PrefabType::RiverBridge).is_empty(),
                "{map:?}"
            );
            assert!(std::ptr::eq(context.get_terrain(), Terrain::none()));
        }
    }

    #[test]
    fn the_loop_uses_the_map_stored_on_the_session_instead_of_choosing_one() {
        // The creation response already told the client this map. A PVE session that carries
        // the river still gets the river, so nothing in the loop re-rolls or overrides it.
        let context = start(GameMap::River, SessionType::PVE);
        assert_eq!(of_type(&context, PrefabType::RiverWater).len(), 8);
        assert!(std::ptr::eq(context.get_terrain(), Terrain::river_layout()));
    }

    #[test]
    fn init_spawns_both_players_and_the_wall() {
        let context = start(GameMap::Grassland, SessionType::PVP);
        let players: Vec<Master> = context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .iter()
            .filter(|object| object.get_type() == PrefabType::Player)
            .map(|object| object.get_master())
            .collect();
        assert_eq!(players, [Master::LeftPlayer, Master::RightPlayer]);
    }

    // ---- GameLoopSpectatorWiringTest ----

    #[test]
    fn hands_the_subscription_registry_to_the_session_on_init() {
        let registry = Arc::new(SwitchableRegistry::default());
        let session = SessionObject::new(
            SessionConfig::new("session-1", 11, 22),
            Arc::new(RecordingSink::default()),
        );
        let context = GameContext::for_test();
        let mut game_loop = GameLoop::new(GameLoopHandle::new(), context, Rc::new(NoSessionHooks));
        game_loop.set_spectator_subscription_registry(Some(registry.clone()));

        game_loop.init(session.clone(), None);

        assert!(!session.has_spectators());
        registry.set(true);
        assert!(session.has_spectators());
        assert!(session.get_game_loop().is_some());
    }

    // ---- sync period (SnapshotBuildFrequencyTest.syncsEveryHalfSecondOfGameTime) ----

    #[test]
    fn syncs_every_half_second_of_game_time() {
        assert_eq!(sync_interval_frames(20), 10);
        assert_eq!(sync_interval_frames(60), 30);
        assert_eq!(sync_interval_frames(120), 60);
        assert_eq!(sync_interval_frames(1), 1);
        assert!(is_sync_frame(1, 60));
        assert!(!is_sync_frame(29, 60));
        assert!(is_sync_frame(30, 60));
    }

    #[test]
    fn counts_frames_for_monitoring() {
        let frames = Rc::new(AtomicUsize::new(0));
        let counter = frames.clone();
        let handle = GameLoopHandle::new();
        let mut body = loop_that(handle.clone(), Rc::new(NoSessionHooks), move |game_loop| {
            if counter.fetch_add(1, Ordering::SeqCst) == 2 {
                game_loop.close();
            }
        });
        body.base.set_timing(LoopTiming::FixedStep(0.05));
        run_loop(&mut body);
        assert_eq!(handle.get_frame_num(), 3);
        assert!(handle.get_last_frame_end_millis() > 0);
    }
}
