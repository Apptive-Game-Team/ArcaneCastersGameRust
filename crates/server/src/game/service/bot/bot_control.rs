//! The bot agents of one session: Java's `WordOnlineLoop.newBotAgent`, its `leftBotAgent` and
//! `rightBotAgent` fields, and the `SessionObject` calls a `BotAgent` makes.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ac_data::bot::bot_persona::{
    BotBrainType as RecordedBrainType, BotPersona as RecordedBotPersona,
    BotTemperament as RecordedTemperament, BotTier as RecordedTier,
};
use ac_sim::game::domain::bot::bot_action::BotInputHandler;
use ac_sim::game::domain::bot::bot_agent::{BotAgent, BotSession};
use ac_sim::game::domain::bot::bot_brain::BotBrain;
use ac_sim::game::domain::bot::bot_magic::BotMagicCatalog;
use ac_sim::game::domain::bot::bot_persona::{BotBrainType, BotPersona, BotTemperament, BotTier};
use ac_sim::game::domain::bot::bot_skill::BotSkill;
use ac_sim::game::domain::bot::rule_decision_source::RuleDecisionSource;
use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::dto::bot::bot_thought_info_dto::BotThoughtInfoDto;
use ac_sim::game::dto::frame::emote_frame_dto::EmoteFrameDto;
use ac_sim::game::dto::frame_message::FrameMessage;
use ac_sim::game::dto::input::input_request_dto::InputRequestDto;
use ac_sim::game::dto::{Emote, Master};
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterScorer;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::system::bot_agent_system::BotAgentSlots;
use ac_sim::game::service::word_online_loop::BotControl;
use ac_sim::game::util::random::JavaRandom;
use tracing::warn;

use crate::bot::llm::bot_decision_source_factory::BotDecisionSourceFactory;
use crate::store::GameStore;

/// Whether a bot plays each side, readable from any thread. Java's input controller asks
/// `gameLoop.getBotAgent(side) != null` on the inbound thread before it queues an emote reply;
/// the agents themselves live on the loop thread here, so the control mirrors their presence.
#[derive(Debug, Default)]
pub struct BotPresence {
    left: AtomicBool,
    right: AtomicBool,
}

impl BotPresence {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn has_bot(&self, side: Master) -> bool {
        match side {
            Master::LeftPlayer => self.left.load(Ordering::Acquire),
            Master::RightPlayer => self.right.load(Ordering::Acquire),
            Master::None => false,
        }
    }

    fn set(&self, side: Master, present: bool) {
        match side {
            Master::LeftPlayer => self.left.store(present, Ordering::Release),
            Master::RightPlayer => self.right.store(present, Ordering::Release),
            Master::None => {}
        }
    }
}

pub fn to_sim_persona(persona: RecordedBotPersona) -> BotPersona {
    BotPersona {
        user_id: persona.user_id,
        name: persona.name,
        tier: match persona.tier {
            RecordedTier::Hospitality => BotTier::Hospitality,
            RecordedTier::Intro => BotTier::Intro,
            RecordedTier::Beginner => BotTier::Beginner,
            RecordedTier::Intermediate => BotTier::Intermediate,
            RecordedTier::Advanced => BotTier::Advanced,
            RecordedTier::Elite => BotTier::Elite,
        },
        thinking_time_ms: persona.thinking_time_ms,
        reaction_interval_frames: persona.reaction_interval_frames,
        counter_aggression: persona.counter_aggression,
        enabled: persona.enabled,
        hospitality: persona.hospitality,
        temperament: match persona.temperament {
            RecordedTemperament::Warm => BotTemperament::Warm,
            RecordedTemperament::Smug => BotTemperament::Smug,
            RecordedTemperament::Timid => BotTemperament::Timid,
            RecordedTemperament::Stoic => BotTemperament::Stoic,
        },
        brain_type: match persona.brain_type {
            RecordedBrainType::Rule => BotBrainType::Rule,
            RecordedBrainType::Jev => BotBrainType::Jev,
            RecordedBrainType::Openrouter => BotBrainType::Openrouter,
        },
        llm_model: persona.llm_model,
    }
}

/// The session's agents. Lives on the loop thread; the bot system reads the same slots.
pub struct SessionBotControl {
    session_object: Arc<SessionObject>,
    slots: Rc<BotAgentSlots>,
    presence: Arc<BotPresence>,
    store: Arc<dyn GameStore>,
    magic_catalog: Arc<dyn BotMagicCatalog>,
    counter_evaluator: Arc<dyn BotCounterScorer>,
    decision_source_factory: Arc<BotDecisionSourceFactory>,
}

impl SessionBotControl {
    pub fn new(
        session_object: Arc<SessionObject>,
        slots: Rc<BotAgentSlots>,
        presence: Arc<BotPresence>,
        store: Arc<dyn GameStore>,
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        decision_source_factory: Arc<BotDecisionSourceFactory>,
    ) -> Self {
        Self {
            session_object,
            slots,
            presence,
            store,
            magic_catalog,
            counter_evaluator,
            decision_source_factory,
        }
    }

    fn agent(&self, side: Master) -> Option<Arc<BotAgent>> {
        use ac_sim::game::service::system::bot_agent_system::BotAgentSource;
        match side {
            Master::LeftPlayer => self.slots.left_bot_agent(),
            Master::RightPlayer => self.slots.right_bot_agent(),
            Master::None => None,
        }
    }

    fn set_agent(&self, side: Master, agent: Option<Arc<BotAgent>>) {
        let present = agent.is_some();
        match side {
            Master::LeftPlayer => self.slots.set_left(agent),
            Master::RightPlayer => self.slots.set_right(agent),
            Master::None => return,
        }
        self.presence.set(side, present);
    }

    /// `botAgent.onOpponentEmote(emote)` for the agent of `bot_side`, read on the loop thread:
    /// the bot may have been swapped out for a reconnecting player since the input was queued.
    pub fn on_opponent_emote(&self, bot_side: Master, emote: Emote) {
        if let Some(agent) = self.agent(bot_side) {
            agent.on_opponent_emote(emote);
        }
    }
}

impl BotControl for SessionBotControl {
    fn new_bot_agent(
        &self,
        game_context: &GameContext,
        side: Master,
        participant_id: i64,
        opponent_novice_progress: f64,
    ) {
        let persona = self
            .store
            .find_bot_persona_or_default(participant_id)
            .unwrap_or_else(|error| panic!("{error}"));
        let persona = to_sim_persona(persona);
        // Java's WordOnlineLoop.newBotAgent: the rule brain, which the factory returns as is or
        // puts behind the LLM provider the persona's brain type asks for.
        let rule = RuleDecisionSource::new(BotBrain::with_skill(
            self.magic_catalog.clone(),
            self.counter_evaluator.clone(),
            persona.clone(),
            opponent_novice_progress,
            BotSkill::for_tier(persona.tier),
            BotAgent::deck_cards(self.session_object.clone(), side),
            Box::new(JavaRandom::from_entropy()),
        ));
        let decision_source = self.decision_source_factory.create(
            &persona,
            self.magic_catalog.clone(),
            self.counter_evaluator.clone(),
            Box::new(rule),
        );
        let agent = BotAgent::with_decision_source(
            Arc::new(SessionBotSession(self.session_object.clone())),
            side,
            persona,
            decision_source,
            game_context.get_parameters().clone(),
        );
        self.set_agent(side, Some(Arc::new(agent)));
    }

    fn remove_bot_agent(&self, side: Master) {
        self.set_agent(side, None);
    }

    fn has_bot_agent(&self, side: Master) -> bool {
        self.agent(side).is_some()
    }
}

/// The session object as a bot sees it.
pub struct SessionBotSession(pub Arc<SessionObject>);

impl BotSession for SessionBotSession {
    fn try_consume_emote_cooldown(&self, side: Master) -> bool {
        self.0.try_consume_emote_cooldown(Some(side))
    }

    fn send_emote(&self, frame: EmoteFrameDto) {
        self.0.send_emote(FrameMessage::Emote(&frame));
    }

    fn send_bot_thought(&self, thought: BotThoughtInfoDto) {
        self.0.send_bot_thought(FrameMessage::BotThought(&thought));
    }
}

/// `MagicInputHandler.handleBotPlayerInput`, through the context's handler.
pub struct ContextBotInputHandler;

impl BotInputHandler for ContextBotInputHandler {
    fn handle_bot_player_input(
        &self,
        game_context: &GameContext,
        bot_side: Master,
        input_request: &InputRequestDto,
    ) {
        match game_context.get_magic_input_handler() {
            Some(handler) => {
                handler.handle_bot_player_input(game_context, bot_side, input_request);
            }
            None => warn!(
                "[Bot {:?}] the session has no magic input handler",
                bot_side
            ),
        }
    }
}
