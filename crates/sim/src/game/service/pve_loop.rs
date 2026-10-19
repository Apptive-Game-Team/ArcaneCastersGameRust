//! Port of `J/game/service/PveLoop.java`.
//!
//! Java's `PveLoop extends WordOnlineLoop` and overrides `init`, `beforeResultCheck`,
//! `hasTimeLimit` and `handleGameEnd`. Here it is the [`WordOnlineLoopHooks`] a PVE session's
//! [`WordOnlineLoop`](super::word_online_loop::WordOnlineLoop) runs with; everything that is PVE
//! engine rather than loop glue lives in [`PveMatch`].
//!
//! Java's input controller answers a `pveSync` by asking `gameContext.getGameLoop() instanceof
//! PveLoop`. The context has no loop here, so `init` registers a [`PveSync`] session service that
//! shares the match with the loop: `ctx.service::<PveSync>()` is the `instanceof` check.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use tracing::{trace, warn};

use super::game_context::GameContext;
use super::game_loop::{GameLoop, OnTerminated};
use super::pve::pve_match::PveMatch;
use super::pve::pve_scenario_components::PveScenarioComponents;
use super::pve::pve_scenario_registry::PveScenarioRegistry;
use super::pve::pve_session_sink::PveSessionSink;
use super::pve_result_checker::PveResultChecker;
use super::result_checker::{ResultChecker, ResultCheckerBase};
use super::word_online_loop::WordOnlineLoopHooks;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::session_object::SessionObject;
use crate::game::dto::Master;
use crate::game::dto::frame_message::FrameMessage;
use crate::game::dto::pve::pve_objective_dto::PveObjectiveDto;
use crate::game::dto::pve::pve_script_event_dto::PveScriptEventDto;

/// Called once when the match result is decided, before it is broadcast. The server writes the
/// cleared stage here (AGENTS.md section 6: a PVE win is recorded before the statistics save and
/// the lobby notification, not after them as Java does).
pub type OnResultDecided = Box<dyn FnOnce(Option<Master>)>;

type SharedMatch = Rc<RefCell<Option<PveMatch>>>;

pub struct PveLoop {
    registry: PveScenarioRegistry,
    components: Rc<dyn PveScenarioComponents>,
    pve_match: SharedMatch,
    on_result_decided: Option<OnResultDecided>,
}

impl PveLoop {
    pub fn new(registry: PveScenarioRegistry, components: Rc<dyn PveScenarioComponents>) -> Self {
        Self {
            registry,
            components,
            pve_match: Rc::new(RefCell::new(None)),
            on_result_decided: None,
        }
    }

    pub fn set_on_result_decided(&mut self, on_result_decided: Option<OnResultDecided>) {
        self.on_result_decided = on_result_decided;
    }

    /// `sendPveStateTo(userId, lastEventSeq)`.
    pub fn send_pve_state_to(&self, game_context: &GameContext, user_id: i64, last_event_seq: i32) {
        send_pve_state_to(&self.pve_match, game_context, user_id, last_event_seq);
    }
}

fn send_pve_state_to(
    pve_match: &SharedMatch,
    game_context: &GameContext,
    user_id: i64,
    last_event_seq: i32,
) {
    if let Some(pve_match) = pve_match.borrow_mut().as_mut() {
        pve_match.send_pve_state_to(game_context, user_id, last_event_seq);
    }
}

/// The session service a PVE loop registers so a `pveSync` input, queued as a game action, can
/// reach the loop's match.
pub struct PveSync {
    pve_match: SharedMatch,
}

impl PveSync {
    /// `PveLoop.sendPveStateTo`, on the loop thread: the current objective and the recent script
    /// events newer than `last_event_seq`, to that user only.
    pub fn send_pve_state_to(&self, game_context: &GameContext, user_id: i64, last_event_seq: i32) {
        send_pve_state_to(&self.pve_match, game_context, user_id, last_event_seq);
    }
}

impl WordOnlineLoopHooks for PveLoop {
    fn init(
        &mut self,
        game_loop: &mut GameLoop,
        session_object: Arc<SessionObject>,
        on_terminated: Option<OnTerminated>,
    ) {
        let game_context = game_loop.get_game_context().clone();
        game_context.init(session_object.clone());
        game_loop.initialize_loop(session_object.clone(), on_terminated, false);

        // PveLoop should always setup a PVE scenario regardless of SessionType guard. An unknown
        // scenario fails the session, as Java's IllegalArgumentException does.
        let sink: Rc<dyn PveSessionSink> = Rc::new(SessionPveSink(session_object.clone()));
        let pve_match = PveMatch::setup(
            &self.registry,
            session_object.get_scenario_id(),
            &game_context,
            sink,
            self.components.clone(),
        )
        .unwrap_or_else(|error| panic!("{error}"));

        game_context.set_result_checker(Rc::new(PveLoopResultChecker::new(
            session_object,
            pve_match.result_checker().clone(),
            game_context.downgrade(),
        )));
        *self.pve_match.borrow_mut() = Some(pve_match);
        game_context.insert_service(Rc::new(PveSync {
            pve_match: self.pve_match.clone(),
        }));
    }

    fn before_result_check(&mut self, game_context: &GameContext) {
        let Some(session_type) = game_context
            .get_session_object()
            .map(|session_object| session_object.get_session_type())
        else {
            return;
        };
        if let Some(pve_match) = self.pve_match.borrow_mut().as_mut() {
            pve_match.before_result_check(game_context, session_type);
        }
    }

    // A boss fight is not a race against the PVP clock: at the time limit the loop compared hp
    // with the untouched right side and scored a loss, which cut long scenarios off mid-fight. A
    // scenario ends on its own objectives or Survive timer, or when the player dies.
    fn has_time_limit(&self) -> bool {
        PveMatch::has_time_limit()
    }

    fn handle_game_end(&mut self, game_loop: &mut GameLoop) {
        let game_context = game_loop.get_game_context().clone();
        let session_object = game_loop
            .get_session_object()
            .cloned()
            .unwrap_or_else(|| panic!("the match ended before the loop had a session"));
        let result_checker = game_context.get_result_checker();

        if let Some(on_result_decided) = self.on_result_decided.take() {
            on_result_decided(result_checker.get_loser());
        }

        result_checker.broadcast_result(PveMatch::game_end_mmr());

        let session_hooks = game_loop.session_hooks().clone();
        for user_id in PveMatch::users_to_mark_online(
            session_object.get_left_user_id(),
            session_object.get_right_user_id(),
        ) {
            session_hooks.mark_online(user_id);
        }
        game_loop.close();
    }
}

/// `PveResultChecker` joined to the `ResultChecker` base. The PVE checker keeps `loser` and
/// `isEnd` itself and needs the context in `checkResult`, which Java reaches through the session
/// object; the base's broadcast and winner rules read the loser through the overrides here.
struct PveLoopResultChecker {
    base: ResultCheckerBase,
    pve: Rc<PveResultChecker>,
    game_context: Weak<GameContext>,
}

impl PveLoopResultChecker {
    fn new(
        session_object: Arc<SessionObject>,
        pve: Rc<PveResultChecker>,
        game_context: Weak<GameContext>,
    ) -> Self {
        Self {
            base: ResultCheckerBase::new(session_object),
            pve,
            game_context,
        }
    }
}

impl ResultChecker for PveLoopResultChecker {
    fn base(&self) -> &ResultCheckerBase {
        &self.base
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn get_loser(&self) -> Option<Master> {
        self.pve.get_loser()
    }

    fn set_is_end(&self, is_end: bool) {
        if is_end {
            self.pve.set_end();
        }
    }

    fn set_end(&self) {
        self.pve.set_end();
    }

    fn set_loser(&self, loser: Master) {
        self.pve.set_loser(loser);
    }

    fn check_result(&self) -> bool {
        match self.game_context.upgrade() {
            Some(game_context) => self.pve.check_result(&game_context),
            None => self.pve.is_end(),
        }
    }
}

/// The session object as the PVE engine sees it.
struct SessionPveSink(Arc<SessionObject>);

impl PveSessionSink for SessionPveSink {
    fn get_left_user_id(&self) -> i64 {
        self.0.get_left_user_id()
    }

    fn get_right_user_id(&self) -> i64 {
        self.0.get_right_user_id()
    }

    fn send_objective(&self, user_id: i64, dto: &PveObjectiveDto) {
        self.0
            .send_frame_info(user_id, FrameMessage::PveObjective(dto));
    }

    fn send_script_event(&self, user_id: i64, dto: &PveScriptEventDto) {
        self.0
            .send_frame_info(user_id, FrameMessage::PveScriptEvent(dto));
    }
}

/// The components the PVE engine adds and removes, as far as they are ported.
///
/// TODO(mob track): `Spawner` and `PveShieldComponent` are not ported yet. Until they are,
/// `SetSpawner` actions and scenario shields log a warning and change nothing; replace the two
/// methods with `go.add_component(Spawner::new(..))` and `PveShieldComponent::new(..)`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PortedPveScenarioComponents;

impl PveScenarioComponents for PortedPveScenarioComponents {
    fn remove_lifetime_components(&self, game_object: &GameObjectRef) {
        for lifetime in game_object.get_components::<TimedSelfDestroyer>() {
            game_object.remove_component(lifetime.as_ref());
        }
    }

    fn remove_spawner(&self, game_object: &GameObjectRef) {
        trace!(
            "[PVE] no Spawner component to remove yet; objectId: {}",
            game_object.get_id()
        );
    }

    fn add_spawner(
        &self,
        game_object: &GameObjectRef,
        prefab_type: Option<PrefabType>,
        interval_seconds: f32,
        count: i32,
    ) {
        warn!(
            "[PVE] Spawner is not ported yet; objectId: {}, prefab: {:?}, interval: {}, count: {}",
            game_object.get_id(),
            prefab_type,
            interval_seconds,
            count
        );
    }

    fn add_shield(&self, game_object: &GameObjectRef, _shield_up: Rc<dyn Fn() -> bool>) {
        warn!(
            "[PVE] PveShieldComponent is not ported yet; objectId: {}",
            game_object.get_id()
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::game::domain::pve::pve_scenario::PveScenario;
    use crate::game::domain::pve::pve_scenario_rules::PveScenarioRules;
    use crate::game::domain::session_object::SessionConfig;
    use crate::game::domain::session_object::test_support::RecordingSink;
    use crate::game::domain::session_type::SessionType;
    use crate::game::service::game_loop::{GameLoopBody, GameLoopHandle};
    use crate::game::service::pve::pve_scenario_registry::{
        PveScenarioSource, PveScenarioSourceError,
    };
    use crate::game::service::session_hooks::test_support::RecordingHooks;
    use crate::game::service::word_online_loop::{NoBotSystem, WordOnlineLoop};

    struct EmptyScenario;

    impl PveScenarioSource for EmptyScenario {
        fn find_by_id(
            &self,
            scenario_id: i64,
        ) -> Result<Option<PveScenario>, PveScenarioSourceError> {
            Ok((scenario_id == 1).then(|| {
                PveScenario::without_shields(
                    vec![],
                    vec![],
                    vec![],
                    PveScenarioRules::default_rules(),
                )
            }))
        }
    }

    fn pve_session(scenario_id: Option<i64>, sink: Arc<RecordingSink>) -> Arc<SessionObject> {
        let mut config = SessionConfig::new("pve-1", 7, -1);
        config.session_type = SessionType::PVE;
        config.scenario_id = scenario_id;
        SessionObject::new(config, sink)
    }

    fn pve_loop(
        hooks: Rc<RecordingHooks>,
        decided: Rc<Cell<Option<Option<Master>>>>,
    ) -> (WordOnlineLoop, Rc<GameContext>) {
        let context = GameContext::for_test();
        let mut hooks_impl = PveLoop::new(
            PveScenarioRegistry::new(Arc::new(EmptyScenario)),
            Rc::new(PortedPveScenarioComponents),
        );
        hooks_impl.set_on_result_decided(Some(Box::new(move |loser| decided.set(Some(loser)))));
        let word_online_loop = WordOnlineLoop::standard(
            GameLoop::new(GameLoopHandle::new(), context.clone(), hooks),
            Box::new(NoBotSystem),
            Box::new(hooks_impl),
        );
        (word_online_loop, context)
    }

    #[test]
    fn init_installs_the_default_scenario_and_registers_the_pve_sync_service() {
        let sink = Arc::new(RecordingSink::default());
        let (mut word_online_loop, context) =
            pve_loop(Rc::new(RecordingHooks::default()), Rc::new(Cell::new(None)));
        word_online_loop.init(pve_session(None, sink), None);

        assert!(context.service::<PveSync>().is_some());
        assert!(!word_online_loop.hooks().has_time_limit());
        assert!(
            context
                .get_result_checker()
                .as_any()
                .downcast_ref::<PveLoopResultChecker>()
                .is_some()
        );
    }

    #[test]
    #[should_panic(expected = "Unknown scenarioId: 9")]
    fn an_unknown_scenario_fails_the_session() {
        let sink = Arc::new(RecordingSink::default());
        let (mut word_online_loop, _) =
            pve_loop(Rc::new(RecordingHooks::default()), Rc::new(Cell::new(None)));
        word_online_loop.init(pve_session(Some(9), sink), None);
    }

    #[test]
    fn a_cleared_scenario_reports_the_result_before_broadcasting_zero_mmr() {
        let sink = Arc::new(RecordingSink::default());
        let hooks = Rc::new(RecordingHooks::default());
        let decided = Rc::new(Cell::new(None));
        let (mut word_online_loop, context) = pve_loop(hooks.clone(), decided.clone());
        word_online_loop.init(pve_session(None, sink.clone()), None);

        context.set_loser(Master::RightPlayer);
        GameLoopBody::handle_game_end(&mut word_online_loop);

        assert_eq!(decided.get(), Some(Some(Master::RightPlayer)));
        let results = sink.sent_to("/game/pve-1/frameInfos/7");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["leftPlayer"], "Win");
        assert_eq!(results[0]["newLeftPlayerMmr"], 0);
        // the bot side (-1) is not marked online, and nothing is rated
        assert_eq!(*hooks.marked_online.borrow(), [7]);
        assert_eq!(hooks.match_results.get(), 0);
    }
}
