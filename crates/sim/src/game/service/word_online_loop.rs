//! Port of `J/game/service/WordOnlineLoop.java`, the loop of every match.
//!
//! `PveLoop` extends the Java class and overrides `init`, `beforeResultCheck`, `hasTimeLimit` and
//! `handleGameEnd`. The port keeps those four as [`WordOnlineLoopHooks`], which a PVE loop
//! implements and passes in; [`PvpLoopHooks`] is the plain match.
//!
//! The bot agents of a Practice match are built by the bot track. The loop decides when a side
//! gets or loses its agent (Java's `initializeBotAgents`, `activateBotForUser`,
//! `deactivateBotForUser`) and asks the context's [`BotControl`] to do it; the bot system that
//! ticks the agents is passed in with the other systems.

use std::rc::Rc;
use std::sync::Arc;

use tracing::info;

use super::game_context::GameContext;
use super::game_loop::{GameLoop, GameLoopBody, LastSnapshot, OnTerminated, is_sync_frame};
use super::system::component_update_system::ComponentUpdateSystem;
use super::system::early_update_system::EarlyUpdateSystem;
use super::system::fever_time_system::FeverTimeSystem;
use super::system::game_action_system::GameActionSystem;
use super::system::game_object_add_remote_system::GameObjectAddRemoteSystem;
use super::system::game_object_state_initial_system::GameObjectStateInitialSystem;
use super::system::game_system::GameSystem;
use super::system::late_update_system::LateUpdateSystem;
use super::system::physic_system::PhysicSystem;
use super::system::sync_frame_data_system::SyncFrameDataSystem;
use crate::game::domain::bot::bot_persona::BotPersona;
use crate::game::domain::session_object::SessionObject;
use crate::game::domain::session_type::SessionType;
use crate::game::dto::Master;

// Keep sending frames for one second so clients can see the final action play out.
pub const GAME_END_GRACE_SECONDS: i32 = 1;

/// The frame message system: built at the top of the frame, sent at the bottom.
pub trait FrameDataPhase: EarlyUpdateSystem + LateUpdateSystem {}

impl<T: EarlyUpdateSystem + LateUpdateSystem> FrameDataPhase for T {}

/// The bot agents of a session (Java keeps them as `WordOnlineLoop` fields). The bot track
/// implements it; the session sets it on the context with `GameContext::set_bot_control`.
pub trait BotControl {
    /// `newBotAgent(sessionObject, side, participantId)`: builds the agent for `side` (persona,
    /// counter evaluator, magic parser) and makes it that side's agent.
    fn new_bot_agent(
        &self,
        game_context: &GameContext,
        side: Master,
        participant_id: i64,
        opponent_novice_progress: f64,
    );

    /// Drops the agent of `side`.
    fn remove_bot_agent(&self, side: Master);

    /// `getBotAgent(side) != null`.
    fn has_bot_agent(&self, side: Master) -> bool;
}

/// What `PveLoop` overrides.
pub trait WordOnlineLoopHooks {
    /// `init(sessionObject, onTerminated)`. The default is the match's own:
    /// [`WordOnlineLoop::default_init`].
    fn init(
        &mut self,
        game_loop: &mut GameLoop,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
    ) {
        WordOnlineLoop::default_init(game_loop, session_object, on_terminated);
    }

    /// Runs every frame after the bots and before the result check.
    fn before_result_check(&mut self, _game_context: &GameContext) {}

    /// Whether the match ends when the game timer runs out. PVE scenarios end on their own win
    /// condition instead.
    fn has_time_limit(&self) -> bool {
        true
    }

    fn handle_game_end(&mut self, game_loop: &mut GameLoop) {
        game_loop.handle_game_end();
    }
}

/// The ordinary match: every hook at its default.
#[derive(Debug, Default, Clone, Copy)]
pub struct PvpLoopHooks;

impl WordOnlineLoopHooks for PvpLoopHooks {}

/// A session without bot support: nothing to tick.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoBotSystem;

impl GameSystem for NoBotSystem {
    fn update(&mut self, _game_context: &GameContext) {}
}

/// The systems of one loop, in Java's constructor order. Boxed so a test can stand in for one.
pub struct WordOnlineSystems {
    pub frame_data_system: Box<dyn FrameDataPhase>,
    pub game_action_system: Box<dyn GameSystem>,
    pub bot_system: Box<dyn GameSystem>,
    pub fever_time_system: Box<dyn GameSystem>,
    pub game_object_state_initial_system: Box<dyn GameSystem>,
    pub component_update_system: Box<dyn GameSystem>,
    pub physic_system: Box<dyn GameSystem>,
    pub game_object_add_remove_system: Box<dyn GameSystem>,
}

impl WordOnlineSystems {
    /// The production systems. `last_snapshot` is the loop's, which the sync system reads.
    pub fn standard(last_snapshot: Rc<LastSnapshot>, bot_system: Box<dyn GameSystem>) -> Self {
        Self {
            frame_data_system: Box::new(SyncFrameDataSystem::new(last_snapshot)),
            game_action_system: Box::new(GameActionSystem),
            bot_system,
            fever_time_system: Box::new(FeverTimeSystem::new()),
            game_object_state_initial_system: Box::new(GameObjectStateInitialSystem),
            component_update_system: Box::new(ComponentUpdateSystem::new()),
            physic_system: Box::new(PhysicSystem::new()),
            game_object_add_remove_system: Box::new(GameObjectAddRemoteSystem),
        }
    }
}

pub struct WordOnlineLoop {
    base: GameLoop,
    systems: WordOnlineSystems,
    hooks: Box<dyn WordOnlineLoopHooks>,
    end_detected_frame: Option<i32>,
    game_end_handled: bool,
    next_paused_sync: Option<std::time::Instant>,
}

impl WordOnlineLoop {
    pub fn new(
        base: GameLoop,
        systems: WordOnlineSystems,
        hooks: Box<dyn WordOnlineLoopHooks>,
    ) -> Self {
        Self {
            base,
            systems,
            hooks,
            end_detected_frame: None,
            game_end_handled: false,
            next_paused_sync: None,
        }
    }

    /// A match loop with the production systems.
    pub fn standard(
        base: GameLoop,
        bot_system: Box<dyn GameSystem>,
        hooks: Box<dyn WordOnlineLoopHooks>,
    ) -> Self {
        let systems = WordOnlineSystems::standard(base.last_snapshot().clone(), bot_system);
        Self::new(base, systems, hooks)
    }

    pub fn base(&self) -> &GameLoop {
        &self.base
    }

    pub fn base_mut(&mut self) -> &mut GameLoop {
        &mut self.base
    }

    pub fn hooks(&self) -> &dyn WordOnlineLoopHooks {
        self.hooks.as_ref()
    }

    pub fn init(
        &mut self,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
    ) {
        let Self { base, hooks, .. } = self;
        hooks.init(base, session_object, on_terminated);
    }

    /// Java's `WordOnlineLoop.init`: set up the context, spawn the field, and give each bot side
    /// of a Practice or PVP match its agent.
    pub fn default_init(
        game_loop: &mut GameLoop,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
    ) {
        let game_context = game_loop.get_game_context().clone();
        game_context.init(session_object.clone());
        game_loop.init(session_object.clone(), on_terminated);
        // A human can be swapped for a bot on the loop thread at any time (ping timeout), and the
        // match end reads the bot persona there too. Both lookups hit the database, so they are
        // done here, before the first frame, and kept on the session.
        // Playground sessions never touch user data and close their ping checker, so nothing
        // takes over.
        if session_object.get_session_type() != SessionType::Playground {
            Self::load_bot_takeover_info(&game_context, &session_object);
        }
        if matches!(
            session_object.get_session_type(),
            SessionType::Practice | SessionType::PVP
        ) {
            Self::initialize_bot_agents(&game_context, &session_object);
        }
    }

    pub fn load_bot_takeover_info(game_context: &GameContext, session_object: &SessionObject) {
        Self::load_participant_takeover_info(
            game_context,
            session_object,
            session_object.get_left_user_id(),
        );
        Self::load_participant_takeover_info(
            game_context,
            session_object,
            session_object.get_right_user_id(),
        );
    }

    fn load_participant_takeover_info(
        game_context: &GameContext,
        session_object: &SessionObject,
        participant_id: i64,
    ) {
        // The session creator reads this on the request thread, all at once; read it here only
        // for a session created without it.
        if session_object.has_takeover_info(participant_id) {
            return;
        }
        let session_hooks = game_context.session_hooks();
        let persona = if participant_id < 0 {
            session_hooks.bot_persona(participant_id)
        } else {
            BotPersona::default_persona()
        };
        session_object.put_bot_persona(participant_id, persona);
        session_object.put_novice_progress(
            participant_id,
            session_hooks.novice_progress(participant_id),
        );
    }

    fn initialize_bot_agents(game_context: &GameContext, session_object: &SessionObject) {
        if session_object.is_left_bot() {
            Self::new_bot_agent(
                game_context,
                session_object,
                Master::LeftPlayer,
                session_object.get_left_user_id(),
            );
        }
        if session_object.is_right_bot() {
            Self::new_bot_agent(
                game_context,
                session_object,
                Master::RightPlayer,
                session_object.get_right_user_id(),
            );
        }
    }

    fn new_bot_agent(
        game_context: &GameContext,
        session_object: &SessionObject,
        side: Master,
        participant_id: i64,
    ) {
        let Some(bot_control) = game_context.get_bot_control() else {
            return;
        };
        let opponent_novice_progress = Self::opponent_novice_progress(session_object, side);
        bot_control.new_bot_agent(game_context, side, participant_id, opponent_novice_progress);
    }

    /// How far the human on the other side is through the tutorial, as loaded at session
    /// creation. The hospitality bot holds
    /// back by exactly this much, so it is read per session rather than stored on the persona -
    /// the same bot faces players at different points and must not treat them alike.
    fn opponent_novice_progress(session_object: &SessionObject, bot_side: Master) -> f64 {
        let opponent_id = if bot_side == Master::LeftPlayer {
            session_object.get_right_user_id()
        } else {
            session_object.get_left_user_id()
        };
        session_object.get_novice_progress(opponent_id)
    }

    /// Whether a bot plays that side (`getBotAgent(side) != null`).
    pub fn has_bot_agent(game_context: &GameContext, side: Master) -> bool {
        game_context
            .get_bot_control()
            .is_some_and(|bot_control| bot_control.has_bot_agent(side))
    }

    // Both bot toggles run on the loop thread: the ping timeout handling queues them on the game
    // action queue rather than swapping the agent out from under a frame.
    pub fn activate_bot_for_user(game_context: &GameContext, user_id: i64) {
        let Some(session_object) = game_context.get_session_object() else {
            return;
        };
        let Some(side) = session_object.get_user_side(user_id) else {
            return;
        };
        if Self::has_bot_agent(game_context, side) {
            return;
        }
        let participant_id = session_object.get_user_id(side).unwrap_or(user_id);
        Self::new_bot_agent(game_context, &session_object, side, participant_id);
        if Self::has_bot_agent(game_context, side) {
            info!(
                "Activated bot control for disconnected user: side={:?}",
                side
            );
        }
    }

    pub fn deactivate_bot_for_user(game_context: &GameContext, user_id: i64) {
        let Some(session_object) = game_context.get_session_object() else {
            return;
        };
        let Some(side) = session_object.get_user_side(user_id) else {
            return;
        };
        let is_bot_side = match side {
            Master::LeftPlayer => session_object.is_left_bot(),
            Master::RightPlayer => session_object.is_right_bot(),
            Master::None => true,
        };
        if is_bot_side || !Self::has_bot_agent(game_context, side) {
            return;
        }
        if let Some(bot_control) = game_context.get_bot_control() {
            bot_control.remove_bot_agent(side);
        }
        info!(
            "Deactivated bot control for reconnected user: side={:?}",
            side
        );
    }

    pub fn update(&mut self) {
        let game_context = self.base.get_game_context().clone();
        let systems = &mut self.systems;

        // External producers enqueue only. This first system phase applies their work on the
        // loop thread before any system reads or mutates the frame's game state.
        systems.game_action_system.update(&game_context);

        let now = std::time::Instant::now();
        let paused = game_context.update_practice_pause(now);
        if paused {
            // 정지 중에는 프레임 번호가 고정되므로 실제 시간으로 동기화 주기를 정한다.
            if self.next_paused_sync.is_some_and(|deadline| now < deadline) {
                return;
            }
            self.next_paused_sync = Some(now + std::time::Duration::from_millis(500));
        } else {
            self.next_paused_sync = None;
            game_context.increment_frame_num();
        }

        // Initial DTOs
        systems.frame_data_system.early_update(&game_context);
        if paused {
            self.base.build_snapshot();
            systems.frame_data_system.late_update(&game_context);
            return;
        }

        systems.fever_time_system.update(&game_context);

        // bot tick (practice bots and pve enemy bots are both handled inside the bot system)
        if self.end_detected_frame.is_none() && !game_context.get_result_checker().check_result() {
            systems.bot_system.update(&game_context);
        }

        self.hooks.before_result_check(&game_context);

        if self.hooks.has_time_limit()
            && self.end_detected_frame.is_none()
            && game_context.get_game_timer().is_end()
        {
            resolve_timed_out_match(&game_context);
            game_context.get_result_checker().set_end();
        }

        // Check for game over
        if game_context.get_result_checker().check_result() {
            let end_detected_frame = *self
                .end_detected_frame
                .get_or_insert(game_context.get_frame_num());
            if !self.game_end_handled
                && game_context.get_frame_num() - end_detected_frame
                    >= GAME_END_GRACE_SECONDS * game_context.get_tick_rate()
            {
                self.game_end_handled = true;
                self.hooks.handle_game_end(&mut self.base);
            }
        }

        let systems = &mut self.systems;
        systems
            .game_object_state_initial_system
            .update(&game_context);

        // Run GameObject's Updates
        systems.component_update_system.update(&game_context);

        systems.physic_system.update(&game_context);

        systems.game_object_add_remove_system.update(&game_context);

        // The snapshot is only read by the sync frame, so it is only built on one. frameNum is
        // incremented once at the top of the frame, so this and SyncFrameDataSystem agree.
        if is_sync_frame(game_context.get_frame_num(), game_context.get_tick_rate()) {
            self.base.build_snapshot();
        }

        self.systems.frame_data_system.late_update(&game_context);
    }
}

// Timed-out matches need a concrete result so rating/stat pipelines can record the match.
fn resolve_timed_out_match(game_context: &GameContext) {
    let result_checker = game_context.get_result_checker();
    if result_checker.get_loser().is_some() {
        return;
    }

    let session_data = game_context.get_game_session_data();
    let left_hp = session_data.left_player_data.borrow().hp;
    let right_hp = session_data.right_player_data.borrow().hp;
    if left_hp == right_hp {
        return;
    }

    let loser = if left_hp < right_hp {
        Master::LeftPlayer
    } else {
        Master::RightPlayer
    };
    result_checker.set_loser(loser);
    info!(
        "[GameResult] resolved timed-out match by hp: leftHp={}, rightHp={}, loser={:?}",
        left_hp, right_hp, loser
    );
}

impl GameLoopBody for WordOnlineLoop {
    fn game_loop(&self) -> &GameLoop {
        &self.base
    }

    fn game_loop_mut(&mut self) -> &mut GameLoop {
        &mut self.base
    }

    fn update(&mut self) {
        WordOnlineLoop::update(self);
    }

    fn handle_game_end(&mut self) {
        self.hooks.handle_game_end(&mut self.base);
    }
}

#[cfg(test)]
mod tests {
    //! `WordOnlineLoopGraceTest`, `SnapshotBuildFrequencyTest` and the bot toggles.

    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::game::domain::session_object::SessionConfig;
    use crate::game::domain::session_object::test_support::RecordingSink;
    use crate::game::service::game_loop::GameLoopHandle;
    use crate::game::service::game_timer::{Clock, GameTimer};
    use crate::game::service::session_hooks::test_support::RecordingHooks;

    const TICK_RATE: i32 = 20;

    #[derive(Default)]
    struct Counter(Rc<Cell<usize>>);

    impl GameSystem for Counter {
        fn update(&mut self, _: &GameContext) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[derive(Default)]
    struct FrameCounter {
        late_updates: Rc<Cell<usize>>,
    }

    impl EarlyUpdateSystem for FrameCounter {
        fn early_update(&mut self, _: &GameContext) {}
    }

    impl LateUpdateSystem for FrameCounter {
        fn late_update(&mut self, _: &GameContext) {
            self.late_updates.set(self.late_updates.get() + 1);
        }
    }

    struct Fixture {
        word_online_loop: WordOnlineLoop,
        context: Rc<GameContext>,
        sink: Arc<RecordingSink>,
        hooks: Rc<RecordingHooks>,
        bot_updates: Rc<Cell<usize>>,
        late_updates: Rc<Cell<usize>>,
    }

    fn stub_systems(
        bot_updates: Rc<Cell<usize>>,
        late_updates: Rc<Cell<usize>>,
    ) -> WordOnlineSystems {
        WordOnlineSystems {
            frame_data_system: Box::new(FrameCounter { late_updates }),
            game_action_system: Box::new(Counter::default()),
            bot_system: Box::new(Counter(bot_updates)),
            fever_time_system: Box::new(Counter::default()),
            game_object_state_initial_system: Box::new(Counter::default()),
            component_update_system: Box::new(Counter::default()),
            physic_system: Box::new(Counter::default()),
            game_object_add_remove_system: Box::new(Counter::default()),
        }
    }

    fn fixture() -> Fixture {
        let sink = Arc::new(RecordingSink::default());
        let session = SessionObject::new(SessionConfig::new("s", 1, 2), sink.clone());
        let context = GameContext::for_test();
        context.set_tick_rate(TICK_RATE).unwrap();
        context.init(session.clone());
        let hooks = Rc::new(RecordingHooks::default());
        let mut base = GameLoop::new(GameLoopHandle::new(), context.clone(), hooks.clone());
        base.set_session_object(session);
        let bot_updates = Rc::new(Cell::new(0));
        let late_updates = Rc::new(Cell::new(0));
        let word_online_loop = WordOnlineLoop::new(
            base,
            stub_systems(bot_updates.clone(), late_updates.clone()),
            Box::new(PvpLoopHooks),
        );
        Fixture {
            word_online_loop,
            context,
            sink,
            hooks,
            bot_updates,
            late_updates,
        }
    }

    impl Fixture {
        fn update(&mut self, frame_num: i32) {
            self.context.set_frame_num(frame_num - 1);
            self.word_online_loop.update();
        }
    }

    #[test]
    fn broadcasts_once_after_twenty_frames_and_keeps_the_first_loser() {
        let mut f = fixture();
        let result_checker = f.context.get_result_checker();
        result_checker.set_loser(Master::LeftPlayer);

        f.update(1);
        assert_eq!(f.sink.count_of_type("result"), 0);
        assert_eq!(f.bot_updates.get(), 0);

        result_checker.set_loser(Master::RightPlayer);
        for frame_num in 2..=TICK_RATE {
            f.update(frame_num);
        }
        assert_eq!(f.sink.count_of_type("result"), 0);

        f.update(TICK_RATE + 1);
        assert_eq!(f.sink.count_of_type("result"), 2);
        f.update(TICK_RATE + 2);
        assert_eq!(result_checker.get_loser(), Some(Master::LeftPlayer));
        assert_eq!(f.sink.count_of_type("result"), 2);
        let rated = f.hooks.rated_matches();
        assert_eq!(rated.len(), 1);
        // the left player lost at equal ratings
        assert_eq!(
            (rated[0].result.new_left_mmr, rated[0].result.new_right_mmr),
            (990, 1010)
        );
        assert_eq!(f.late_updates.get(), (TICK_RATE + 2) as usize);
        assert!(f.word_online_loop.base().handle().is_stop_requested());
    }

    struct CountingClock {
        now: i64,
        reads: Cell<usize>,
    }

    impl Clock for CountingClock {
        fn current_time_millis(&self) -> i64 {
            self.reads.set(self.reads.get() + 1);
            self.now
        }
    }

    #[test]
    fn timed_out_match_resolves_only_once_and_uses_the_same_grace_period() {
        let mut f = fixture();
        {
            let session_data = f.context.get_game_session_data();
            session_data.left_player_data.borrow_mut().hp = 10;
            session_data.right_player_data.borrow_mut().hp = 20;
        }
        let clock = Rc::new(CountingClock {
            now: 0,
            reads: Cell::new(0),
        });
        // a match of 1 ms that started at 0, read at 0 + nothing: over as soon as it is read
        *f.context.game_timer_mut() = GameTimer::with_durations(0, 0, clock.clone());
        clock.reads.set(0);

        f.update(1);
        assert_eq!(
            f.context.get_result_checker().get_loser(),
            Some(Master::LeftPlayer)
        );
        assert_eq!(f.sink.count_of_type("result"), 0);

        f.context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .hp = 30;
        for frame_num in 2..=TICK_RATE + 1 {
            f.update(frame_num);
        }

        assert_eq!(
            f.context.get_result_checker().get_loser(),
            Some(Master::LeftPlayer)
        );
        assert_eq!(clock.reads.get(), 1);
        assert_eq!(f.sink.count_of_type("result"), 2);
    }

    // ---- SnapshotBuildFrequencyTest ----

    fn snapshots_built(tick_rate: i32, frames: std::ops::RangeInclusive<i32>) -> usize {
        let f = fixture();
        f.context.set_tick_rate(tick_rate).unwrap();
        let mut word_online_loop = f.word_online_loop;
        let snapshot = word_online_loop.base().last_snapshot().clone();
        let mut built = 0;
        let mut last_frame = snapshot.get_last_snapshot_frame_num();
        for frame_num in frames {
            f.context.set_frame_num(frame_num - 1);
            word_online_loop.update();
            if snapshot.get_last_snapshot_frame_num() != last_frame {
                built += 1;
                last_frame = snapshot.get_last_snapshot_frame_num();
            }
        }
        built
    }

    #[test]
    fn builds_the_snapshot_on_the_first_frame_and_every_half_second() {
        for tick_rate in [20, 60] {
            // 1.5 seconds of game time
            assert_eq!(snapshots_built(tick_rate, 1..=tick_rate * 3 / 2), 1 + 3);
        }
    }

    #[test]
    fn builds_no_snapshot_between_the_first_frame_and_half_a_second() {
        for tick_rate in [20, 60] {
            assert_eq!(snapshots_built(tick_rate, 2..=tick_rate / 2 - 1), 0);
        }
    }

    // ---- bot toggles ----

    #[derive(Default)]
    struct Agents {
        sides: RefCell<Vec<(Master, i64, f64)>>,
    }

    impl BotControl for Agents {
        fn new_bot_agent(&self, _: &GameContext, side: Master, participant_id: i64, progress: f64) {
            self.sides
                .borrow_mut()
                .push((side, participant_id, progress));
        }
        fn remove_bot_agent(&self, side: Master) {
            self.sides.borrow_mut().retain(|(s, _, _)| *s != side);
        }
        fn has_bot_agent(&self, side: Master) -> bool {
            self.sides.borrow().iter().any(|(s, _, _)| *s == side)
        }
    }

    fn practice(left: i64, right: i64) -> (Rc<GameContext>, Rc<Agents>) {
        session_of_type(SessionType::Practice, left, right)
    }

    fn session_of_type(
        session_type: SessionType,
        left: i64,
        right: i64,
    ) -> (Rc<GameContext>, Rc<Agents>) {
        let (context, agents, _, _) = session_with_hooks(session_type, left, right);
        (context, agents)
    }

    fn practice_with_hooks(
        left: i64,
        right: i64,
    ) -> (
        Rc<GameContext>,
        Rc<Agents>,
        Rc<RecordingHooks>,
        Arc<SessionObject>,
    ) {
        session_with_hooks(SessionType::Practice, left, right)
    }

    fn session_with_hooks(
        session_type: SessionType,
        left: i64,
        right: i64,
    ) -> (
        Rc<GameContext>,
        Rc<Agents>,
        Rc<RecordingHooks>,
        Arc<SessionObject>,
    ) {
        let mut config = SessionConfig::new("s", left, right);
        config.session_type = session_type;
        let session = SessionObject::new(config, Arc::new(RecordingSink::default()));
        let context = GameContext::for_test();
        let agents = Rc::new(Agents::default());
        context.set_bot_control(Some(agents.clone()));
        let hooks = Rc::new(RecordingHooks::default());
        let mut word_online_loop = WordOnlineLoop::standard(
            GameLoop::new(GameLoopHandle::new(), context.clone(), hooks.clone()),
            Box::new(NoBotSystem),
            Box::new(PvpLoopHooks),
        );
        word_online_loop.init(session.clone(), None);
        (context, agents, hooks, session)
    }

    #[test]
    fn init_loads_both_participants_and_takeover_makes_no_database_call() {
        let (context, agents, hooks, session) = practice_with_hooks(5, -9);

        assert!(session.get_bot_persona(-9).hospitality);
        assert!(!session.get_bot_persona(5).hospitality);
        assert_eq!(session.get_novice_progress(5), 0.5);
        // only the bot is looked up as a persona; both sides are read for tutorial progress
        assert_eq!(*hooks.persona_lookups.borrow(), [-9]);
        assert_eq!(*hooks.progress_lookups.borrow(), [5, -9]);

        hooks.persona_lookups.borrow_mut().clear();
        hooks.progress_lookups.borrow_mut().clear();
        WordOnlineLoop::activate_bot_for_user(&context, 5);

        assert_eq!(agents.sides.borrow().len(), 2);
        assert!(hooks.persona_lookups.borrow().is_empty());
        assert!(hooks.progress_lookups.borrow().is_empty());
    }

    #[test]
    fn an_unloaded_session_answers_the_defaults() {
        let session = SessionObject::new(
            SessionConfig::new("s", 5, -9),
            Arc::new(RecordingSink::default()),
        );
        assert_eq!(session.get_bot_persona(-9), BotPersona::default_persona());
        assert_eq!(session.get_novice_progress(5), 1.0);
    }

    #[test]
    fn a_practice_match_gives_the_bot_side_its_agent_with_the_opponents_progress() {
        let (_, agents) = practice(5, -9);
        assert_eq!(*agents.sides.borrow(), [(Master::RightPlayer, -9, 0.5)]);
    }

    #[test]
    fn a_pvp_match_filled_with_a_bot_gives_the_bot_side_its_agent() {
        let (_, agents) = session_of_type(SessionType::PVP, 5, -9);
        assert_eq!(*agents.sides.borrow(), [(Master::RightPlayer, -9, 0.5)]);
    }

    #[test]
    fn a_disconnected_human_gets_a_bot_until_they_return() {
        let (context, agents) = practice(5, -9);

        WordOnlineLoop::activate_bot_for_user(&context, 5);
        WordOnlineLoop::activate_bot_for_user(&context, 5);
        assert!(WordOnlineLoop::has_bot_agent(&context, Master::LeftPlayer));
        assert_eq!(agents.sides.borrow().len(), 2);

        WordOnlineLoop::deactivate_bot_for_user(&context, 5);
        assert!(!WordOnlineLoop::has_bot_agent(&context, Master::LeftPlayer));
        // the bot's own side keeps its agent
        WordOnlineLoop::deactivate_bot_for_user(&context, -9);
        assert!(WordOnlineLoop::has_bot_agent(&context, Master::RightPlayer));
    }

    #[test]
    fn practice_hover_freezes_frames_and_sends_a_fresh_sync() {
        let context = GameContext::for_test();
        let sink = Arc::new(RecordingSink::default());
        let mut config = SessionConfig::new("hover", 5, -9);
        config.session_type = SessionType::Practice;
        let session = SessionObject::new(config, sink.clone());
        let mut game_loop = WordOnlineLoop::standard(
            GameLoop::new(
                GameLoopHandle::new(),
                context.clone(),
                Rc::new(RecordingHooks::default()),
            ),
            Box::new(NoBotSystem),
            Box::new(PvpLoopHooks),
        );
        game_loop.init(session.clone(), None);
        game_loop.update();
        let frame = context.get_frame_num();
        let mana = context
            .get_game_session_data()
            .left_player_data
            .borrow()
            .mana;

        session.submit_action("cardHover", |context| context.set_card_hover(5, true));
        game_loop.update();
        game_loop.update();
        assert_eq!(context.get_frame_num(), frame);
        assert_eq!(
            context
                .get_game_session_data()
                .left_player_data
                .borrow()
                .mana,
            mana
        );
        let messages = sink.sent_to("/game/hover/frameInfos/5");
        let paused = messages.last().unwrap();
        assert_eq!(paused["type"], "sync");
        assert_eq!(paused["practicePaused"], true);

        session.submit_action("cardHover", |context| context.set_card_hover(5, false));
        game_loop.update();
        assert_eq!(context.get_frame_num(), frame + 1);
        assert!(!context.get_game_timer().is_paused());

        context.set_card_hover(5, true);
        assert!(context.update_practice_pause(std::time::Instant::now()));
        assert!(
            !context.update_practice_pause(
                std::time::Instant::now() + std::time::Duration::from_secs(2)
            )
        );
    }

    #[test]
    fn a_full_frame_runs_with_the_production_systems() {
        let (context, _) = practice(5, -9);
        let mut word_online_loop = WordOnlineLoop::standard(
            GameLoop::new(
                GameLoopHandle::new(),
                context.clone(),
                Rc::new(RecordingHooks::default()),
            ),
            Box::new(NoBotSystem),
            Box::new(PvpLoopHooks),
        );
        word_online_loop.update();
        // the players, the wall and the terrain entered the field
        assert!(context.get_game_objects().len() >= 3);
    }
}
