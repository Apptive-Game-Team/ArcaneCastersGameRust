//! Port of `J/game/service/system/BotAgentSystem.java`.
//!
//! Java submits the think job to a shared `ExecutorService` and the bot pushes its cast back with
//! `GameContext.submitAction`. Here the system submits to an injected [`BotThinkExecutor`] (the
//! server crate provides a thread pool; [`SynchronousBotThinkExecutor`] runs the job inline for
//! tests), the job owns an immutable `BotEye`, and the cast comes back through
//! `GameContext::action_sender()`, which is `Send`.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tracing::{debug, error, trace};

use crate::game::domain::bot::bot_agent::BotAgent;
use crate::game::domain::bot::bot_clock::MillisClock;
use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::bot::bot_visible_object::MobHpReader;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;
use crate::game::service::system::game_system::GameSystem;
use crate::game::util::panics::panic_message;

/// One think pass, ready to run on any thread.
pub type BotThinkJob = Box<dyn FnOnce() + Send>;

/// `ExecutorService botExecutorService`.
pub trait BotThinkExecutor: Send + Sync {
    fn submit(&self, job: BotThinkJob);
}

/// Runs the job on the calling thread before `submit` returns. For tests and tools that want a
/// deterministic frame.
#[derive(Debug, Default, Clone, Copy)]
pub struct SynchronousBotThinkExecutor;

impl BotThinkExecutor for SynchronousBotThinkExecutor {
    fn submit(&self, job: BotThinkJob) {
        job();
    }
}

/// `gameContext.getGameLoop().getLeftBotAgent()` and `getRightBotAgent()`: the loop owns the
/// agents, and the system asks it every frame. Loop thread only.
pub trait BotAgentSource {
    fn left_bot_agent(&self) -> Option<Arc<BotAgent>>;
    fn right_bot_agent(&self) -> Option<Arc<BotAgent>>;
}

/// A plain pair of slots, for a loop (or a test) that has no agent holder of its own.
#[derive(Default)]
pub struct BotAgentSlots {
    left: RefCell<Option<Arc<BotAgent>>>,
    right: RefCell<Option<Arc<BotAgent>>>,
}

impl BotAgentSlots {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_left(&self, agent: Option<Arc<BotAgent>>) {
        *self.left.borrow_mut() = agent;
    }

    pub fn set_right(&self, agent: Option<Arc<BotAgent>>) {
        *self.right.borrow_mut() = agent;
    }
}

impl BotAgentSource for BotAgentSlots {
    fn left_bot_agent(&self) -> Option<Arc<BotAgent>> {
        self.left.borrow().clone()
    }

    fn right_bot_agent(&self) -> Option<Arc<BotAgent>> {
        self.right.borrow().clone()
    }
}

/// How the snapshot reads hit points off a mob; see [`MobHpReader`].
pub type SharedMobHpReader = Rc<dyn Fn(&GameObject) -> Option<i32>>;

pub struct BotAgentSystem {
    executor: Arc<dyn BotThinkExecutor>,
    agents: Rc<dyn BotAgentSource>,
    mob_hp: SharedMobHpReader,
    clock: Arc<dyn MillisClock>,
    left_bot_processing: Arc<AtomicBool>,
    right_bot_processing: Arc<AtomicBool>,
}

impl BotAgentSystem {
    pub fn new(
        executor: Arc<dyn BotThinkExecutor>,
        agents: Rc<dyn BotAgentSource>,
        mob_hp: SharedMobHpReader,
        clock: Arc<dyn MillisClock>,
    ) -> Self {
        Self {
            executor,
            agents,
            mob_hp,
            clock,
            left_bot_processing: Arc::new(AtomicBool::new(false)),
            right_bot_processing: Arc::new(AtomicBool::new(false)),
        }
    }

    fn submit_bot_if_needed(
        &self,
        bot_agent: Option<Arc<BotAgent>>,
        delta_time: f32,
        processing: &Arc<AtomicBool>,
        game_context: &GameContext,
        bot_side: Master,
        label: &'static str,
    ) {
        let Some(bot_agent) = bot_agent else {
            return;
        };
        if !bot_agent.should_process(delta_time) {
            return;
        }

        if processing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            // Taken here, on the loop thread, mid-frame but with nothing else mutating game
            // state. The executor gets an immutable copy and never reaches back into the live
            // objects.
            let mob_hp: MobHpReader<'_> = &*self.mob_hp;
            bot_agent.decision_source().observe(game_context, bot_side);
            // Game time rather than wall time, so motion reads the same at any tick rate or
            // speed.
            let game_time_seconds =
                game_context.get_frame_num() as f64 / game_context.get_tick_rate() as f64;
            let bot_eye = BotEye::observe_at(
                game_context.get_game_session_data(),
                bot_side,
                mob_hp,
                game_time_seconds,
            );
            let action_sender = game_context.action_sender();
            let processing = processing.clone();
            debug!("[BotSystem] Submitting {} Bot task", label);
            self.executor.submit(Box::new(move || {
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    bot_agent.on_tick(&bot_eye, &action_sender);
                }));
                if let Err(payload) = outcome {
                    error!(
                        "[BotSystem] {} bot agent execution error: {}",
                        label,
                        panic_message(payload.as_ref())
                    );
                }
                processing.store(false, Ordering::Release);
            }));
        } else {
            trace!(
                "[BotSystem] {} bot is still processing, skipping this tick",
                label
            );
        }
    }

    fn update_emote(bot_agent: Option<Arc<BotAgent>>, game_context: &GameContext, now_millis: i64) {
        if let Some(bot_agent) = bot_agent {
            bot_agent.update_emote(game_context.get_game_session_data(), now_millis);
        }
    }
}

impl GameSystem for BotAgentSystem {
    fn update(&mut self, game_context: &GameContext) {
        trace!(
            "[BotSystem] Triggering bot tick at frame {}",
            game_context.get_frame_num()
        );

        let delta_time = game_context.get_delta_time();
        let left = self.agents.left_bot_agent();
        let right = self.agents.right_bot_agent();
        self.submit_bot_if_needed(
            left.clone(),
            delta_time,
            &self.left_bot_processing,
            game_context,
            Master::LeftPlayer,
            "Left",
        );
        self.submit_bot_if_needed(
            right.clone(),
            delta_time,
            &self.right_bot_processing,
            game_context,
            Master::RightPlayer,
            "Right",
        );

        // Emotes are decided here, on the loop thread, rather than inside the executor tick: the
        // director reads the health of both sides live and sends through the session directly,
        // and it is cheap enough to ask every frame.
        let now_millis = self.clock.now_millis();
        Self::update_emote(left, game_context, now_millis);
        Self::update_emote(right, game_context, now_millis);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::bot::bot_agent::BotSession;
    use crate::game::domain::bot::bot_brain::BotBrain;
    use crate::game::domain::bot::bot_clock::SystemMillisClock;
    use crate::game::domain::bot::bot_emote_director::BotEmoteDirector;
    use crate::game::domain::bot::bot_magic::{BotMagic, BotMagicCatalog};
    use crate::game::domain::bot::bot_persona::{
        BotBrainType, BotPersona, BotTemperament, BotTier,
    };
    use crate::game::domain::bot::bot_spell_stats::test_support::TestMagic;
    use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
    use crate::game::domain::bot::rule_decision_source::RuleDecisionSource;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::dto::bot::bot_thought_info_dto::BotThoughtInfoDto;
    use crate::game::dto::frame::emote_frame_dto::EmoteFrameDto;
    use crate::game::service::bot::bot_counter_evaluator::BotCounterScorer;
    use crate::game::util::random::JavaRandom;
    use std::sync::Mutex;

    struct CountingSession {
        thoughts: Mutex<i32>,
    }

    impl BotSession for CountingSession {
        fn try_consume_emote_cooldown(&self, _: Master) -> bool {
            true
        }
        fn send_emote(&self, _: EmoteFrameDto) {}
        fn send_bot_thought(&self, _: BotThoughtInfoDto) {
            *self.thoughts.lock().unwrap() += 1;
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

    fn bot_agent(session: Arc<CountingSession>) -> Arc<BotAgent> {
        let persona = BotPersona {
            user_id: -1,
            name: "system".to_string(),
            tier: BotTier::Elite,
            thinking_time_ms: 0,
            reaction_interval_frames: 1,
            counter_aggression: 0.0,
            enabled: true,
            hospitality: false,
            temperament: BotTemperament::Stoic,
            brain_type: BotBrainType::Rule,
            llm_model: None,
        };
        let magic: Arc<dyn BotMagic> =
            Arc::new(TestMagic::summon(5, "spirit", PrefabType::FireSpirit, 1));
        let brain = BotBrain::with_random(
            Arc::new(OneMagic(magic)),
            Arc::new(NoCounters),
            persona.clone(),
            0.5,
            Box::new(JavaRandom::new(1)),
        );
        let director =
            BotEmoteDirector::with_random(persona.temperament, Box::new(JavaRandom::new(2)));
        let parameters = Parameters::new(Arc::new(
            MapParameterSource::new()
                .with("spirit", "mana_cost", 3.0)
                .with("spirit", "range", 6.0),
        ));
        Arc::new(BotAgent::with_parts(
            session,
            Box::new(RuleDecisionSource::new(brain)),
            director,
            Master::LeftPlayer,
            persona,
            parameters,
            Arc::new(SystemMillisClock),
        ))
    }

    fn system(slots: Rc<BotAgentSlots>, executor: Arc<dyn BotThinkExecutor>) -> BotAgentSystem {
        BotAgentSystem::new(
            executor,
            slots,
            Rc::new(|_| None),
            Arc::new(SystemMillisClock),
        )
    }

    #[test]
    fn a_due_bot_thinks_on_the_executor_and_queues_its_cast() {
        let context = GameContext::for_test();
        context.set_delta_time(0.05);
        context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .cards
            .push(5);
        context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .mana = 10;
        let session = Arc::new(CountingSession {
            thoughts: Mutex::new(0),
        });
        let slots = Rc::new(BotAgentSlots::new());
        slots.set_left(Some(bot_agent(session.clone())));
        let mut system = system(slots, Arc::new(SynchronousBotThinkExecutor));

        // reaction_interval_frames 1 is one 20-FPS frame, so the first 0.05 s frame is due
        system.update(&context);

        assert_eq!(context.pending_action_count(), 1);
        assert_eq!(*session.thoughts.lock().unwrap(), 1);
    }

    #[test]
    fn a_bot_still_thinking_is_not_submitted_again() {
        struct Parked(Mutex<Vec<BotThinkJob>>);
        impl BotThinkExecutor for Parked {
            fn submit(&self, job: BotThinkJob) {
                self.0.lock().unwrap().push(job);
            }
        }

        let context = GameContext::for_test();
        context.set_delta_time(0.05);
        let session = Arc::new(CountingSession {
            thoughts: Mutex::new(0),
        });
        let slots = Rc::new(BotAgentSlots::new());
        slots.set_left(Some(bot_agent(session)));
        let executor = Arc::new(Parked(Mutex::new(Vec::new())));
        let mut system = system(slots, executor.clone());

        system.update(&context);
        system.update(&context);
        assert_eq!(
            executor.0.lock().unwrap().len(),
            1,
            "second frame is skipped"
        );

        let job = executor.0.lock().unwrap().pop().unwrap();
        std::thread::spawn(job).join().unwrap();
        system.update(&context);
        assert_eq!(
            executor.0.lock().unwrap().len(),
            1,
            "free again after the job ended"
        );
    }

    #[test]
    fn a_failing_think_job_frees_the_bot() {
        struct PanickingExecutor;
        impl BotThinkExecutor for PanickingExecutor {
            fn submit(&self, job: BotThinkJob) {
                job();
            }
        }

        let context = GameContext::for_test();
        context.set_delta_time(0.05);
        // a session whose thought sink panics stands in for any failure inside on_tick
        struct Exploding;
        impl BotSession for Exploding {
            fn try_consume_emote_cooldown(&self, _: Master) -> bool {
                true
            }
            fn send_emote(&self, _: EmoteFrameDto) {}
            fn send_bot_thought(&self, _: BotThoughtInfoDto) {
                panic!("sink is down");
            }
        }
        let good = bot_agent(Arc::new(CountingSession {
            thoughts: Mutex::new(0),
        }));
        let exploding = {
            let magic: Arc<dyn BotMagic> =
                Arc::new(TestMagic::summon(5, "spirit", PrefabType::FireSpirit, 1));
            let persona = BotPersona {
                thinking_time_ms: 0,
                ..good.persona().clone()
            };
            Arc::new(BotAgent::with_parts(
                Arc::new(Exploding),
                Box::new(RuleDecisionSource::new(BotBrain::with_random(
                    Arc::new(OneMagic(magic)),
                    Arc::new(NoCounters),
                    persona.clone(),
                    0.5,
                    Box::new(JavaRandom::new(1)),
                ))),
                BotEmoteDirector::with_random(persona.temperament, Box::new(JavaRandom::new(2))),
                Master::LeftPlayer,
                persona,
                Parameters::new(Arc::new(
                    MapParameterSource::new()
                        .with("spirit", "mana_cost", 3.0)
                        .with("spirit", "range", 6.0),
                )),
                Arc::new(SystemMillisClock),
            ))
        };
        context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .cards
            .push(5);
        context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .mana = 10;
        let slots = Rc::new(BotAgentSlots::new());
        slots.set_left(Some(exploding));
        let mut system = system(slots, Arc::new(PanickingExecutor));

        system.update(&context);

        assert!(!system.left_bot_processing.load(Ordering::SeqCst));
    }
}
