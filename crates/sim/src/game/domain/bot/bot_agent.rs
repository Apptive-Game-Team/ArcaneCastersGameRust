//! Port of `J/game/domain/bot/BotAgent.java`.

use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tracing::{debug, trace};

use crate::game::domain::bot::bot_action::BotAction;
use crate::game::domain::bot::bot_brain::{BotBrain, DeckCards, InputDecision};
use crate::game::domain::bot::bot_clock::{MillisClock, SystemMillisClock};
use crate::game::domain::bot::bot_decision_source::BotDecisionSource;
use crate::game::domain::bot::bot_emote_director::BotEmoteDirector;
use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::bot::bot_magic::{BotMagicCatalog, INVALID_MAGIC_ID};
use crate::game::domain::bot::bot_persona::BotPersona;
use crate::game::domain::bot::bot_side_util;
use crate::game::domain::bot::bot_skill::BotSkill;
use crate::game::domain::bot::cast_deadline::CastDeadline;
use crate::game::domain::bot::rule_decision_source::RuleDecisionSource;
use crate::game::domain::game_session_data::GameSessionData;
use crate::game::domain::parameters::Parameters;
use crate::game::domain::session_object::SessionObject;
use crate::game::dto::bot::bot_thought_info_dto::BotThoughtInfoDto;
use crate::game::dto::frame::emote_frame_dto::EmoteFrameDto;
use crate::game::dto::input::input_request_dto::InputRequestDto;
use crate::game::dto::{Emote, Master};
use crate::game::service::bot::bot_counter_evaluator::BotCounterScorer;
use crate::game::service::game_action_queue::GameActionSender;
use crate::game::service::game_context::GameContext;
use crate::game::util::interval_timer::IntervalTimer;
use crate::game::util::random::JavaRandom;

static NEXT_ID: AtomicI32 = AtomicI32::new(0);
const THOUGHT_INTERVAL_MILLIS: i64 = 10_000;

/// What the bot needs from Java's `SessionObject`. The server crate implements it over the real
/// session. Shared with the bot executor thread (`send_bot_thought` runs from `on_tick`), so
/// `Send + Sync`; a cast goes back to the loop through the action sender instead.
pub trait BotSession: Send + Sync {
    /// `tryConsumeEmoteCooldown(side)`: the cooldown every side shares; false means it refused.
    fn try_consume_emote_cooldown(&self, side: Master) -> bool;

    /// `sendEmote(EmoteFrameDto)`.
    fn send_emote(&self, frame: EmoteFrameDto);

    /// `sendBotThought(BotThoughtInfoDto)`.
    fn send_bot_thought(&self, thought: BotThoughtInfoDto);
}

struct PendingDecision {
    decision: InputDecision,
    ready_at_millis: i64,
}

/// One bot on one side of a session.
///
/// Shared as `Arc<BotAgent>` between the loop thread (`should_process`, `update_emote`,
/// `on_opponent_emote`) and the bot executor thread (`on_tick`). Java keeps `pendingDecision` and
/// `lastDecision` as volatile fields and relies on `BotAgentSystem` running one tick at a time;
/// here each is behind its own short lock that is never held across a call out.
pub struct BotAgent {
    bot_action: BotAction,
    decision_source: Box<dyn BotDecisionSource>,

    session: Arc<dyn BotSession>,
    parameters: Parameters,
    bot_side: Master,
    persona: BotPersona,
    cast_deadline: CastDeadline,
    emote_director: Mutex<BotEmoteDirector>,
    clock: Arc<dyn MillisClock>,

    // Written by the bot executor thread in on_tick and read by the loop thread in
    // should_process. A should_process that reads a stale value at worst submits a tick that
    // returns immediately, or skips one reaction interval.
    pending_decision: Mutex<Option<PendingDecision>>,
    last_decision: Mutex<Option<InputDecision>>,

    // Read and advanced only by the loop thread, in should_process.
    reaction_timer: Mutex<IntervalTimer>,

    next_thought_at_millis: AtomicI64,
}

impl BotAgent {
    /// The rule brain at the persona tier's skill, with the wall clock and generators seeded
    /// from entropy (Java's `ThreadLocalRandom`).
    ///
    /// `parameters` is what Java reads as `gameLoop.parameters`; `deck_cards` is
    /// [`BotAgent::deck_cards`] of the session in production.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session: Arc<dyn BotSession>,
        magic_catalog: Arc<dyn BotMagicCatalog>,
        bot_side: Master,
        persona: BotPersona,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        opponent_novice_progress: f64,
        parameters: Parameters,
        deck_cards: DeckCards,
    ) -> Self {
        let bot_brain = BotBrain::with_skill(
            magic_catalog,
            counter_evaluator,
            persona.clone(),
            opponent_novice_progress,
            BotSkill::for_tier(persona.tier),
            deck_cards,
            Box::new(JavaRandom::from_entropy()),
        );
        Self::with_decision_source(
            session,
            bot_side,
            persona,
            Box::new(RuleDecisionSource::new(bot_brain)),
            parameters,
        )
    }

    /// Every card of the bot's deck, copies included, as the session dealt it.
    pub fn deck_cards(session_object: Arc<SessionObject>, bot_side: Master) -> DeckCards {
        Arc::new(move || {
            if bot_side == Master::LeftPlayer {
                session_object.get_left_deck_card_ids()
            } else {
                session_object.get_right_deck_card_ids()
            }
        })
    }

    /// A bot that takes its casts from `decision_source`: the rule brain, or an LLM provider
    /// with the rule brain behind it, as the persona's brain type picks. Wall clock, and an emote
    /// director seeded from entropy.
    pub fn with_decision_source(
        session: Arc<dyn BotSession>,
        bot_side: Master,
        persona: BotPersona,
        decision_source: Box<dyn BotDecisionSource>,
        parameters: Parameters,
    ) -> Self {
        let emote_director = BotEmoteDirector::new(persona.normalized_temperament());
        Self::with_parts(
            session,
            decision_source,
            emote_director,
            bot_side,
            persona,
            parameters,
            Arc::new(SystemMillisClock),
        )
    }

    /// The injection point: a decision source and an emote director with seeded generators, and
    /// a clock a test can move.
    pub fn with_parts(
        session: Arc<dyn BotSession>,
        decision_source: Box<dyn BotDecisionSource>,
        emote_director: BotEmoteDirector,
        bot_side: Master,
        persona: BotPersona,
        parameters: Parameters,
        clock: Arc<dyn MillisClock>,
    ) -> Self {
        let now = clock.now_millis();
        debug!(
            "BotAgent initialized for side: {:?}, persona: {}, brain: {}",
            bot_side,
            persona.name,
            persona.normalized_brain_type()
        );
        Self {
            bot_action: BotAction::new(),
            decision_source,
            session,
            parameters,
            bot_side,
            cast_deadline: CastDeadline::for_tier(persona.tier, now),
            persona,
            emote_director: Mutex::new(emote_director),
            clock,
            pending_decision: Mutex::new(None),
            last_decision: Mutex::new(None),
            reaction_timer: Mutex::new(IntervalTimer::new()),
            next_thought_at_millis: AtomicI64::new(now + THOUGHT_INTERVAL_MILLIS),
        }
    }

    pub fn decision_source(&self) -> &dyn BotDecisionSource {
        self.decision_source.as_ref()
    }

    pub fn bot_side(&self) -> Master {
        self.bot_side
    }

    pub fn persona(&self) -> &BotPersona {
        &self.persona
    }

    pub fn last_decision(&self) -> Option<InputDecision> {
        lock(&self.last_decision).clone()
    }

    /// Sends the emote the bot's temperament asks for on this frame, if any.
    ///
    /// Runs on the loop thread, not on the bot executor, so it reads the live health of both
    /// sides rather than a [`BotEye`] snapshot. The bot goes through the same cooldown a player
    /// does; an emote the cooldown refuses is dropped, which is that cooldown's own contract.
    pub fn update_emote(&self, game_session_data: &GameSessionData, now_millis: i64) {
        let own_hp = bot_side_util::get_player_data(game_session_data, self.bot_side)
            .borrow()
            .hp;
        let enemy_hp = bot_side_util::get_player_data(
            game_session_data,
            bot_side_util::get_enemy_side(self.bot_side),
        )
        .borrow()
        .hp;

        let emote = lock(&self.emote_director).next_emote(now_millis, own_hp, enemy_hp);
        let Some(emote) = emote else {
            return;
        };
        if !self.session.try_consume_emote_cooldown(self.bot_side) {
            debug!(
                "[BotAgent {:?}] Emote {:?} dropped by the cooldown",
                self.bot_side, emote
            );
            return;
        }
        debug!("[BotAgent {:?}] Emote {:?}", self.bot_side, emote);
        self.session
            .send_emote(EmoteFrameDto::new(self.bot_side, emote));
    }

    /// Hands the director an emote the other side just sent this bot, so it can answer.
    ///
    /// Runs on the loop thread: the input controller queues the notification rather than
    /// deciding on the inbound thread. The answer itself goes out of
    /// [`update_emote`](Self::update_emote) a second or two later.
    pub fn on_opponent_emote(&self, emote: Emote) {
        lock(&self.emote_director).on_opponent_emote(emote, self.clock.now_millis());
    }

    pub fn should_process(&self, delta_time: f32) -> bool {
        // Advanced on every frame, before the checks below can short-circuit it, so the
        // reaction cadence counts game time and not how often this happened to be asked.
        let reaction_due = lock(&self.reaction_timer)
            .advance(delta_time, self.persona.reaction_interval_seconds())
            > 0;
        self.should_publish_periodic_thought()
            || self.has_ready_pending_decision()
            || (lock(&self.pending_decision).is_none() && reaction_due)
    }

    fn has_ready_pending_decision(&self) -> bool {
        lock(&self.pending_decision)
            .as_ref()
            .is_some_and(|pending| self.clock.now_millis() >= pending.ready_at_millis)
    }

    /// Runs on the bot executor thread against an immutable snapshot taken by the loop thread.
    /// A decided cast goes back to the loop through `action_sender`
    /// (`GameContext::action_sender()`).
    pub fn on_tick(&self, bot_eye: &BotEye, action_sender: &GameActionSender<GameContext>) {
        trace!("[BotAgent {:?}] Tick start", self.bot_side);

        if self.dispatch_pending_decision_if_ready(action_sender) {
            return;
        }
        if self.should_publish_periodic_thought() {
            self.publish_periodic_thought();
        }
        if lock(&self.pending_decision).is_some() {
            return;
        }

        debug!(
            "[BotAgent {:?}] State: Mana={}, Cards={:?}, VisibleObjects={}",
            self.bot_side,
            bot_eye.mana,
            bot_eye.card_list,
            bot_eye.game_object_list.len()
        );

        let decision = self.decision_source.think(
            bot_eye,
            &self.parameters,
            self.bot_side,
            self.cast_deadline.overdue(self.clock.now_millis()),
        );

        match decision {
            Some(decision) => {
                let ready_at_millis =
                    self.clock.now_millis() + self.persona.normalized_thinking_time_ms() as i64;
                debug!(
                    "[BotAgent {:?}] Decision scheduled: {} at {:?}, readyAt={}",
                    self.bot_side, decision.magic_id, decision.target, ready_at_millis
                );
                *lock(&self.pending_decision) = Some(PendingDecision {
                    decision,
                    ready_at_millis,
                });
                self.dispatch_pending_decision_if_ready(action_sender);
            }
            None => trace!("[BotAgent {:?}] No action decided", self.bot_side),
        }
    }

    fn dispatch_pending_decision_if_ready(
        &self,
        action_sender: &GameActionSender<GameContext>,
    ) -> bool {
        // Read once and cleared in the same step: the other thread can touch the slot between a
        // check and a use.
        let decision = {
            let mut pending = lock(&self.pending_decision);
            match pending.as_ref() {
                Some(candidate) if self.clock.now_millis() >= candidate.ready_at_millis => {
                    pending.take().map(|taken| taken.decision)
                }
                _ => None,
            }
        };
        let Some(decision) = decision else {
            return false;
        };
        if !self.decision_source.decision_is_current(&decision) {
            return false;
        }
        *lock(&self.last_decision) = Some(decision.clone());

        debug!(
            "[BotAgent {:?}] Dispatching decision: {} at {:?}",
            self.bot_side, decision.magic_id, decision.target
        );
        let input_request = InputRequestDto {
            r#type: Some("useMagic".to_string()),
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            magic_id: decision.magic_id,
            position: Some(decision.target),
            ..InputRequestDto::default()
        };
        self.bot_action
            .use_card(action_sender, input_request, self.bot_side);
        self.cast_deadline.record_cast(self.clock.now_millis());
        self.publish_bot_thought(&decision);
        true
    }

    fn should_publish_periodic_thought(&self) -> bool {
        self.clock.now_millis() >= self.next_thought_at_millis.load(Ordering::Acquire)
    }

    fn publish_periodic_thought(&self) {
        let decision = lock(&self.last_decision)
            .clone()
            .unwrap_or_else(|| InputDecision {
                magic_id: INVALID_MAGIC_ID,
                target: bot_side_util::get_player_position(self.bot_side),
                rule_id: "idle.observing".to_string(),
                reason: "No action has been selected yet; observing the battlefield.".to_string(),
            });
        self.publish_bot_thought(&decision);
    }

    fn publish_bot_thought(&self, decision: &InputDecision) {
        self.next_thought_at_millis.store(
            self.clock.now_millis() + THOUGHT_INTERVAL_MILLIS,
            Ordering::Release,
        );
        self.session.send_bot_thought(BotThoughtInfoDto::new(
            self.bot_side,
            decision.rule_id.clone(),
            decision.reason.clone(),
            if decision.magic_id == INVALID_MAGIC_ID {
                Vec::new()
            } else {
                vec![decision.magic_id]
            },
            decision.target,
        ));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::bot::bot_magic::BotMagic;
    use crate::game::domain::bot::bot_persona::{BotBrainType, BotTemperament, BotTier};
    use crate::game::domain::bot::bot_spell_stats::test_support::TestMagic;
    use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::parameters::MapParameterSource;

    struct RecordingSession {
        thoughts: Mutex<Vec<BotThoughtInfoDto>>,
        emotes: Mutex<Vec<EmoteFrameDto>>,
        allow_emote: bool,
    }

    impl RecordingSession {
        fn new(allow_emote: bool) -> Arc<Self> {
            Arc::new(Self {
                thoughts: Mutex::new(Vec::new()),
                emotes: Mutex::new(Vec::new()),
                allow_emote,
            })
        }
    }

    impl BotSession for RecordingSession {
        fn try_consume_emote_cooldown(&self, _: Master) -> bool {
            self.allow_emote
        }
        fn send_emote(&self, frame: EmoteFrameDto) {
            self.emotes.lock().unwrap().push(frame);
        }
        fn send_bot_thought(&self, thought: BotThoughtInfoDto) {
            self.thoughts.lock().unwrap().push(thought);
        }
    }

    struct FakeClock(AtomicI64);

    impl MillisClock for FakeClock {
        fn now_millis(&self) -> i64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    struct OneMagic(Arc<dyn BotMagic>);

    impl BotMagicCatalog for OneMagic {
        fn get_magic(&self, magic_id: i64) -> Option<Arc<dyn BotMagic>> {
            (magic_id == self.0.id()).then(|| self.0.clone())
        }
        fn get_all_magics(&self) -> Vec<Arc<dyn BotMagic>> {
            vec![self.0.clone()]
        }
    }

    struct NoCounters;

    impl BotCounterScorer for NoCounters {
        fn evaluate(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
            0.0
        }
        fn evaluate_vulnerability(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
            0.0
        }
    }

    // reaction_interval_frames counts 20-FPS frames: 8 of them is 0.4 s, 2.5 reactions a second.
    fn persona(thinking_time_ms: i32) -> BotPersona {
        BotPersona {
            user_id: 1,
            name: "cadence".to_string(),
            tier: BotTier::Beginner,
            thinking_time_ms,
            reaction_interval_frames: 8,
            counter_aggression: 0.25,
            enabled: true,
            hospitality: false,
            temperament: BotTemperament::Warm,
            brain_type: BotBrainType::Rule,
            llm_model: None,
        }
    }

    fn agent(
        session: Arc<RecordingSession>,
        clock: Arc<FakeClock>,
        thinking_time_ms: i32,
    ) -> BotAgent {
        let magic: Arc<dyn BotMagic> =
            Arc::new(TestMagic::summon(5, "spirit", PrefabType::FireSpirit, 1));
        let persona = persona(thinking_time_ms);
        let brain = BotBrain::with_random(
            Arc::new(OneMagic(magic)),
            Arc::new(NoCounters),
            persona.clone(),
            0.5,
            Box::new(JavaRandom::new(1)),
        );
        let director =
            BotEmoteDirector::with_random(BotTemperament::Warm, Box::new(JavaRandom::new(1)));
        let parameters = Parameters::new(Arc::new(
            MapParameterSource::new()
                .with("spirit", "mana_cost", 3.0)
                .with("spirit", "range", 6.0),
        ));
        BotAgent::with_parts(
            session,
            Box::new(RuleDecisionSource::new(brain)),
            director,
            Master::RightPlayer,
            persona,
            parameters,
            clock,
        )
    }

    fn fresh_agent() -> (BotAgent, Arc<RecordingSession>, Arc<FakeClock>) {
        let session = RecordingSession::new(true);
        let clock = Arc::new(FakeClock(AtomicI64::new(1_000_000)));
        (agent(session.clone(), clock.clone(), 250), session, clock)
    }

    fn hand_eye() -> BotEye {
        BotEye::new(vec![], vec![5], 10, 100)
    }

    fn assert_send_sync<T: Send + Sync + 'static>() {}

    #[test]
    fn the_agent_can_be_shared_with_the_executor_thread() {
        assert_send_sync::<BotAgent>();
    }

    fn reactions_at(tick_rate: i32) -> (i32, i32) {
        let (agent, _, _) = fresh_agent();
        let delta_time = 1.0 / tick_rate as f32;
        let mut reactions = 0;
        let mut first_reaction_frame = -1;

        // 8 s of game time, short of the 10 s periodic thought that would also answer true.
        for frame in 1..=8 * tick_rate {
            if agent.should_process(delta_time) {
                reactions += 1;
                if first_reaction_frame < 0 {
                    first_reaction_frame = frame;
                }
            }
        }
        (reactions, first_reaction_frame)
    }

    #[test]
    fn reacts_as_often_per_second_at_any_tick_rate() {
        for tick_rate in [20, 60] {
            let (reactions, first_reaction_frame) = reactions_at(tick_rate);

            assert_eq!(reactions, 20, "tick rate {tick_rate}");
            assert_eq!(
                first_reaction_frame as f64 / tick_rate as f64,
                0.4,
                "tick rate {tick_rate}"
            );
        }
    }

    #[test]
    fn a_decision_waits_out_the_thinking_time_before_it_is_queued() {
        let (agent, session, clock) = fresh_agent();
        let context = GameContext::for_test();
        let sender = context.action_sender();

        agent.on_tick(&hand_eye(), &sender);
        assert!(agent.last_decision().is_none());
        assert_eq!(context.pending_action_count(), 0);
        assert!(
            !agent.should_process(0.0),
            "a pending decision that is not ready yet is waited out"
        );

        clock.0.fetch_add(249, Ordering::SeqCst);
        assert!(!agent.has_ready_pending_decision());
        clock.0.fetch_add(1, Ordering::SeqCst);
        assert!(agent.has_ready_pending_decision());
        assert!(
            agent.should_process(0.0),
            "a ready pending decision wakes the agent"
        );

        agent.on_tick(&hand_eye(), &sender);
        let decision = agent.last_decision().unwrap();
        assert_eq!(decision.magic_id, 5);
        assert_eq!(context.pending_action_count(), 1);
        let thoughts = session.thoughts.lock().unwrap();
        assert_eq!(thoughts.len(), 1);
        assert_eq!(thoughts[0].cards, [5]);
        assert_eq!(thoughts[0].bot_side, Master::RightPlayer);
    }

    #[test]
    fn a_zero_thinking_time_dispatches_in_the_same_tick() {
        let session = RecordingSession::new(true);
        let clock = Arc::new(FakeClock(AtomicI64::new(0)));
        let agent = agent(session.clone(), clock, 0);
        let context = GameContext::for_test();

        agent.on_tick(&hand_eye(), &context.action_sender());

        assert_eq!(context.pending_action_count(), 1);
        assert_eq!(agent.last_decision().unwrap().rule_id, "score.best-value");
    }

    #[test]
    fn publishes_an_idle_thought_every_ten_seconds_until_it_has_decided_anything() {
        let (agent, session, clock) = fresh_agent();
        let context = GameContext::for_test();

        clock.0.fetch_add(THOUGHT_INTERVAL_MILLIS, Ordering::SeqCst);
        // an empty hand decides nothing, so only the periodic thought goes out
        agent.on_tick(
            &BotEye::new(vec![], vec![], 10, 100),
            &context.action_sender(),
        );

        let thoughts = session.thoughts.lock().unwrap();
        assert_eq!(thoughts.len(), 1);
        assert_eq!(thoughts[0].rule_id, "idle.observing");
        assert!(thoughts[0].cards.is_empty());
        assert_eq!(
            thoughts[0].target,
            bot_side_util::get_player_position(Master::RightPlayer)
        );
    }

    #[test]
    fn a_refused_emote_cooldown_drops_the_emote() {
        let session = RecordingSession::new(false);
        let clock = Arc::new(FakeClock(AtomicI64::new(0)));
        let agent = agent(session.clone(), clock, 0);
        let context = GameContext::for_test();
        let data = context.get_game_session_data();

        // the greeting is due 3 to 8 seconds after the first frame
        for tick in 0..100 {
            agent.update_emote(data, tick * 100);
        }

        assert!(session.emotes.lock().unwrap().is_empty());
    }

    #[test]
    fn sends_the_emote_the_director_asks_for() {
        let session = RecordingSession::new(true);
        let clock = Arc::new(FakeClock(AtomicI64::new(0)));
        let agent = agent(session.clone(), clock, 0);
        let context = GameContext::for_test();

        for tick in 0..100 {
            agent.update_emote(context.get_game_session_data(), tick * 100);
        }

        let emotes = session.emotes.lock().unwrap();
        assert_eq!(emotes.len(), 1);
        assert_eq!(emotes[0].emote, Emote::Greet);
        assert_eq!(emotes[0].side, Master::RightPlayer);
    }
}
