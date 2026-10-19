//! Port of `J/game/domain/bot/BotBrain.java`.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock};

use tracing::{debug, error, trace};

use crate::game::domain::bot::blast_target_selector;
use crate::game::domain::bot::board_value::BoardValue;
use crate::game::domain::bot::bot_capability::BotCapability;
use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::bot::bot_magic::{BotMagic, BotMagicCatalog, MagicRef};
use crate::game::domain::bot::bot_persona::{BotPersona, BotTier};
use crate::game::domain::bot::bot_side_util;
use crate::game::domain::bot::bot_skill::BotSkill;
use crate::game::domain::bot::bot_spell_stats::{BotSpellStats, UNKNOWN_MANA_COST};
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::deck_profile::DeckProfile;
use crate::game::domain::bot::game_planner;
use crate::game::domain::bot::hospitality_director::{self, HospitalityDirector};
use crate::game::domain::bot::lethal_rule::LethalRule;
use crate::game::domain::bot::mob_cluster_combo_rule::MobClusterComboRule;
use crate::game::domain::bot::motion_tracker::MotionTracker;
use crate::game::domain::bot::placement_planner::{self, Options};
use crate::game::domain::bot::priority_rule::PriorityRule;
use crate::game::domain::bot::scored_play::{self, ScoredPlay};
use crate::game::domain::bot::seed_spirit_combo_rule::SeedSpiritComboRule;
use crate::game::domain::bot::summon_relevance;
use crate::game::domain::bot::think_context::ThinkContext;
use crate::game::domain::bot::threat_assessment::ThreatAssessment;
use crate::game::domain::bot::unit_catalogue::UnitCatalogue;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::domain::parameters::Parameters;
use crate::game::domain::player_data::MAX_CARD_NUM;
use crate::game::dto::Master;
use crate::game::service::bot::bot_counter_evaluator::BotCounterScorer;
use crate::game::util::panics::panic_message;
use crate::game::util::random::{JavaRandom, RandomGenerator};

#[derive(Debug, Clone, PartialEq)]
pub struct InputDecision {
    pub magic_id: i64,
    pub target: Vector3,
    pub rule_id: String,
    pub reason: String,
}

pub const VALUE_RULE: &str = "score.best-value";
pub const CYCLE_RULE: &str = "cycle.low-utility";

/// Tried in this order; the first rule that finds a play wins. Finishing the game comes before any
/// combo.
static PRIORITY_RULES: [&dyn PriorityRule; 3] =
    [&LethalRule, &SeedSpiritComboRule, &MobClusterComboRule];

/// Tempo value of removing one enemy from the field, on top of the damage itself.
pub const KILL_TEMPO_BONUS: f64 = 8.0;

/// Board value a placement card is worth. One card is one cast now, so it is a flat term. With
/// [`BotCapability::SummonStrength`] this is what the catalogue's average summon is worth.
pub const PLACEMENT_VALUE_PER_CAST: f64 = 6.0;

/// How much full defensive pressure inflates the value of putting a body down.
pub const DEFENSE_URGENCY_WEIGHT: f64 = 1.5;

/// Scales the tag-based counter score into the same range as the damage-based scores.
pub const COUNTER_WEIGHT: f64 = 3.0;

/// Rough time from the cast going out to the spell landing, on top of the persona's thinking
/// time. Spells do not describe their own delay in a way the bot can read, so this is a modest
/// allowance rather than a measurement.
pub const CAST_RESOLUTION_SECONDS: f64 = 0.25;

/// Below this pressure the bot is calm enough to save mana instead of spending it.
pub const CALM_PRESSURE: f64 = 0.35;

/// How much better per mana a card must be before it is worth waiting for.
pub const SAVE_MARGIN: f64 = 1.25;

/// Every card of the bot's deck, copies included, as the session dealt it; an empty list when it
/// is unknown. Java's `Supplier<List<Long>>`.
pub type DeckCards = Arc<dyn Fn() -> Vec<i64> + Send + Sync>;

/// A deck nobody knows (Java's `List::of`).
pub fn unknown_deck() -> DeckCards {
    Arc::new(Vec::new)
}

/// Decides what the bot casts and where.
///
/// Every affordable card in hand becomes a candidate. Offensive cards are scored by the damage
/// the blast would actually convert at its best landing spot; placement cards are scored by how
/// much the bot needs a body on the field right now. Both are divided by the card's real mana
/// cost, so the choice is value per mana rather than "the biggest thing in hand".
///
/// How well each of those judgements is made depends on the bot's [`BotSkill`]: a
/// [`BotCapability`] switches on each refinement, and [`PriorityRule`]s that the skill knows are
/// tried before any of the scoring.
///
/// Runs on the bot executor thread, so the brain is `Send + Sync`. Java draws from
/// `ThreadLocalRandom`; here the brain owns an injected generator behind a lock (`new` seeds it
/// from entropy, `with_random` takes one), and `think_seeded` takes an explicit generator for
/// tests, like Java's package-private `think(..., Random)`. The motion tracker and the deck
/// profile are per-match state behind a lock and a once-cell for the same reason.
pub struct BotBrain {
    magic_catalog: Arc<dyn BotMagicCatalog>,
    counter_evaluator: Arc<dyn BotCounterScorer>,
    persona: BotPersona,
    skill: BotSkill,
    motion_tracker: Mutex<MotionTracker>,
    deck_cards: DeckCards,
    // Read once per match on the first think that needs it; the deck does not change.
    deck_profile: OnceLock<DeckProfile>,

    /// `Some` only for the tutorial opponent; every other tier scores plays the ordinary way.
    hospitality_director: Option<HospitalityDirector>,

    random: Mutex<Box<dyn RandomGenerator + Send>>,
}

impl BotBrain {
    pub fn new(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        persona: BotPersona,
    ) -> Self {
        Self::with_opponent_novice_progress(
            magic_catalog,
            counter_evaluator,
            persona,
            hospitality_director::DEFAULT_BOARD_SHARE,
        )
    }

    /// `opponent_novice_progress` is how far the human opponent is through the tutorial; the
    /// share of their board a hospitality bot may match. Ignored by other tiers.
    pub fn with_opponent_novice_progress(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        persona: BotPersona,
        opponent_novice_progress: f64,
    ) -> Self {
        Self::with_random(
            magic_catalog,
            counter_evaluator,
            persona,
            opponent_novice_progress,
            Box::new(JavaRandom::from_entropy()),
        )
    }

    /// The skill of the persona's tier and an unknown deck, with an injected generator.
    pub fn with_random(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        persona: BotPersona,
        opponent_novice_progress: f64,
        random: Box<dyn RandomGenerator + Send>,
    ) -> Self {
        let skill = BotSkill::for_tier(persona.tier);
        Self::with_skill(
            magic_catalog,
            counter_evaluator,
            persona,
            opponent_novice_progress,
            skill,
            unknown_deck(),
            random,
        )
    }

    /// Java's six-argument constructor, plus the generator.
    ///
    /// `skill` is what this bot knows how to do, normally `BotSkill::for_tier` of the persona.
    /// `deck_cards` gives every card of the bot's deck, copies included, as the session dealt it;
    /// an empty list when it is unknown.
    pub fn with_skill(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        persona: BotPersona,
        opponent_novice_progress: f64,
        skill: BotSkill,
        deck_cards: DeckCards,
        random: Box<dyn RandomGenerator + Send>,
    ) -> Self {
        let hospitality_director = (persona.tier == BotTier::Hospitality)
            .then(|| HospitalityDirector::new(opponent_novice_progress));
        Self {
            magic_catalog,
            counter_evaluator,
            persona,
            skill,
            motion_tracker: Mutex::new(MotionTracker::new()),
            deck_cards,
            deck_profile: OnceLock::new(),
            hospitality_director,
            random: Mutex::new(random),
        }
    }

    pub fn skill(&self) -> &BotSkill {
        &self.skill
    }

    // Runs on the bot executor thread. Everything it reads about the world comes from the
    // snapshot, never from a live GameObject; parameters are loaded once per session and
    // read-only after that.
    pub fn think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
    ) -> Option<InputDecision> {
        self.think_overdue(bot_eye, parameters, bot_side, false)
    }

    /// `overdue`: the bot has been silent long enough that standing still would read as going
    /// easy on the player, so it must not hold out for a better moment.
    pub fn think_overdue(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        let mut random = self
            .random
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.think_inner(bot_eye, parameters, bot_side, overdue, random.as_mut())
    }

    /// Java's package-private `think(botEye, parameters, botSide, Random)`.
    pub fn think_seeded(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        random: &mut dyn RandomGenerator,
    ) -> Option<InputDecision> {
        self.think_inner(bot_eye, parameters, bot_side, false, random)
    }

    /// Same, with the overdue flag.
    pub fn think_seeded_overdue(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
        random: &mut dyn RandomGenerator,
    ) -> Option<InputDecision> {
        self.think_inner(bot_eye, parameters, bot_side, overdue, random)
    }

    // Java wraps the whole pass in catch (Exception) and answers with no decision.
    fn think_inner(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
        random: &mut dyn RandomGenerator,
    ) -> Option<InputDecision> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.decide(bot_eye, parameters, bot_side, overdue, random)
        }));
        match result {
            Ok(decision) => decision,
            Err(payload) => {
                error!(
                    "[Bot {:?}] Bot think error: {}",
                    bot_side,
                    panic_message(payload.as_ref())
                );
                None
            }
        }
    }

    fn decide(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
        random: &mut dyn RandomGenerator,
    ) -> Option<InputDecision> {
        let card_list = &bot_eye.card_list;
        let mana = bot_eye.mana;
        trace!(
            "[Bot {:?}] Start thinking with cards={:?}, mana={}",
            bot_side, card_list, mana
        );
        // Watched before anything can return early, so the next think measures motion against
        // this frame rather than one several reactions old.
        let velocities: HashMap<i32, Vector3> = if self.skill.has(BotCapability::LeadTargeting) {
            self.motion_tracker
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .observe(bot_eye)
        } else {
            HashMap::new()
        };
        if card_list.is_empty() {
            return None;
        }

        let player_pos = bot_side_util::get_player_position(bot_side);
        let enemy_side = bot_side_util::get_enemy_side(bot_side);
        let enemies: Vec<BotVisibleObject> = bot_eye
            .game_object_list
            .iter()
            .filter(|object| object.master == enemy_side)
            .copied()
            .collect();

        let spell_stats = BotSpellStats::new(parameters.clone());
        let units = self.needs_unit_catalogue().then(|| {
            UnitCatalogue::new(
                self.magic_catalog.as_ref(),
                &spell_stats,
                parameters.clone(),
            )
        });
        let weighed = |object: &BotVisibleObject| {
            units
                .as_ref()
                .map_or(1.0, |units| units.relative_threat(object))
        };
        let counted = |_: &BotVisibleObject| 1.0;
        let threat_strength: &dyn Fn(&BotVisibleObject) -> f64 =
            if units.is_some() && self.skill.has(BotCapability::ThreatStrength) {
                &weighed
            } else {
                &counted
            };
        let threats = ThreatAssessment::observe_with_strength(
            &bot_eye.game_object_list,
            enemy_side,
            player_pos,
            bot_eye.enemy_player_hp,
            threat_strength,
            self.skill.has(BotCapability::AllyCover),
        );
        let aimed_threats = threats.led_by(&velocities, self.lead_seconds());
        let aggression = self.aggression(bot_eye, &threats, bot_side);

        // 접대 봇의 보드는 플레이어 보드의 일정 비율 아래로만 간다. 한 번의 소환만 비교하면 싼
        // 유닛을 계속 쌓아 결국 따라붙으므로, 이미 깔아 둔 것까지 더해서 본다. 비율과 마나로
        // 재는 이유는 각각 HospitalityDirector와 BoardValue에 적어 두었다.
        let mut mana_budget = i32::MAX;
        if let Some(director) = &self.hospitality_director {
            let board_value = BoardValue::new(
                self.magic_catalog.as_ref(),
                &spell_stats,
                parameters.clone(),
            );
            let enemy_board_mana = board_value.mana_on_field(&bot_eye.game_object_list, enemy_side);
            let own_board_mana = board_value.mana_on_field(&bot_eye.game_object_list, bot_side);
            mana_budget = director.summon_allowance(enemy_board_mana, own_board_mana);
            debug!(
                "[Bot {:?}] Hospitality board: enemy={} own={} budget={}",
                bot_side, enemy_board_mana, own_board_mana, mana_budget
            );
        }

        let hand = self.resolve_hand(card_list);
        if hand.is_empty() {
            trace!(
                "[Bot {:?}] No card in hand resolves to a known magic",
                bot_side
            );
            return None;
        }

        let context = ThinkContext::new(
            &hand,
            mana,
            &spell_stats,
            &bot_eye.game_object_list,
            player_pos,
            bot_side,
            enemy_side,
            &threats,
            &self.skill,
            random,
        );

        // Tutorial hospitality rules only permit summons. Priority rules are combat tactics, so
        // they run for ordinary tiers and still precede the value scorer.
        if self.hospitality_director.is_none() {
            for rule in PRIORITY_RULES {
                if !self.skill.has(rule.capability()) {
                    continue;
                }
                if let Some(chosen) = rule.find(&context) {
                    debug!(
                        "[Bot {:?}] Chose priority rule {}: {}",
                        bot_side, chosen.rule_id, chosen.reason
                    );
                    return Some(chosen.into_decision());
                }
            }
        }

        let max_mana = max_mana(parameters);
        if self.hospitality_director.is_none()
            && self.skill.has(BotCapability::GamePlan)
            && !overdue
            && threats.pressure() < CALM_PRESSURE
        {
            let deck = self.deck_profile(&spell_stats);
            let placement = |magic: &MagicRef| -> Vector3 {
                let options = self.placement_options(magic.as_ref(), units.as_ref());
                placement_planner::plan_with_options(
                    player_pos,
                    spell_stats.cast_range(magic.as_ref()),
                    bot_side,
                    &threats,
                    options,
                    &mut **context.random(),
                )
            };
            let plan = game_planner::plan(&context, max_mana, parameters, deck, &placement);
            if plan.saving() {
                debug!(
                    "[Bot {:?}] Saving mana for a wave of fighters. mana={}",
                    bot_side, mana
                );
                return None;
            }
            if let Some(chosen) = plan.play {
                debug!(
                    "[Bot {:?}] Chose plan {}: {}",
                    bot_side, chosen.rule_id, chosen.reason
                );
                return Some(chosen.into_decision());
            }
        }

        let mut plays: Vec<ScoredPlay> = Vec::new();
        let mut worth_saving_for: Vec<ScoredPlay> = Vec::new();
        let mut has_affordable_card = false;
        let mut cheapest_affordable: Option<&MagicRef> = None;
        let mut cheapest_cost = i32::MAX;

        for magic in &hand {
            if self.hospitality_director.is_some() && !is_summon(magic.as_ref()) {
                continue;
            }

            let cost = spell_stats.mana_cost(magic.as_ref());
            if cost >= UNKNOWN_MANA_COST {
                continue;
            }
            if cost > mana {
                // Not castable now, but a card the bot will be able to pay for is worth knowing
                // about when deciding whether to spend what it has.
                if self.skill.has(BotCapability::ManaDiscipline) && cost <= max_mana {
                    if let Some(play) = self.build_play(
                        magic,
                        cost,
                        aggression,
                        &context,
                        &aimed_threats,
                        units.as_ref(),
                        &enemies,
                    ) {
                        worth_saving_for.push(play);
                    }
                }
                continue;
            }
            // A summon with nothing to do is mana for nothing, unless the hand is full or mana
            // is about to overflow anyway: then casting it frees its slot for a card that does.
            if self.skill.has(BotCapability::SummonRelevance)
                && is_summon(magic.as_ref())
                && !summon_relevance::relevant(magic.as_ref(), &context, parameters)
                && !hand_full(card_list)
                && !(max_mana > 0 && mana >= max_mana - game_planner::CAP_MARGIN)
            {
                continue;
            }
            has_affordable_card = true;

            // 이번 소환이 놓인 뒤에도 봇 보드가 플레이어 보드보다 약해야 한다. 지킬 수 없으면
            // 소환하지 않는다 - 데드라인이 있어도 이 규칙은 깨지 않는다. 플레이어보다 센 것을 한
            // 번 내놓는 순간 접대는 실패하고, 그건 잠깐 조용한 것보다 나쁘다.
            if cost >= mana_budget {
                continue;
            }

            if cost < cheapest_cost {
                cheapest_cost = cost;
                cheapest_affordable = Some(magic);
            }

            if let Some(play) = self.build_play(
                magic,
                cost,
                aggression,
                &context,
                &aimed_threats,
                units.as_ref(),
                &enemies,
            ) {
                plays.push(play);
            }
        }

        if !plays.is_empty() {
            let chosen = choose_play(plays);
            let saving = if hand_full(card_list) {
                None
            } else {
                saving_for(&chosen, worth_saving_for, threats.pressure(), overdue)
            };
            if let Some(saving) = saving {
                debug!(
                    "[Bot {:?}] Saving mana for {} (score={}) over {} (score={}), pressure={}",
                    bot_side,
                    saving.magic_id,
                    saving.score,
                    chosen.magic_id,
                    chosen.score,
                    threats.pressure()
                );
                return None;
            }
            debug!(
                "[Bot {:?}] Chose {} at {:?} (score={}, cost={}, pressure={})",
                bot_side,
                chosen.magic_id,
                chosen.target,
                chosen.score,
                chosen.cost,
                threats.pressure()
            );
            return Some(chosen.into_decision());
        }

        // Holding for mana is the right play for a bot that is trying to win. For one that has
        // been quiet too long it is the wrong one: the player reads the pause, not the reason for
        // it. A card is one magic now, so there is nothing cheaper to cycle into when nothing in
        // hand is affordable - the only thing left is to wait.
        if !has_affordable_card {
            debug!(
                "[Bot {:?}] Waiting for mana; nothing in hand is affordable. mana={}",
                bot_side, mana
            );
            return None;
        }

        // Something is affordable but nothing scored a target, which is what happens to an
        // offensive card with an empty field. Overdue, the bot spends the cheapest one anyway.
        if let Some(cheapest) = cheapest_affordable.filter(|_| overdue) {
            let target = placement_planner::plan_with_options(
                player_pos,
                spell_stats.cast_range(cheapest.as_ref()),
                bot_side,
                &threats,
                self.placement_options(cheapest.as_ref(), units.as_ref()),
                &mut **context.random(),
            );
            debug!(
                "[Bot {:?}] Chose to cycle card: {} at {:?}",
                bot_side,
                cheapest.name(),
                target
            );
            return Some(InputDecision {
                magic_id: cheapest.id(),
                target,
                rule_id: CYCLE_RULE.to_string(),
                reason: format!(
                    "No card scored a target; cycling the cheapest affordable card {}.",
                    cheapest.name()
                ),
            });
        }

        trace!("[Bot {:?}] No valid actions found this tick", bot_side);
        None
    }

    /// The hand, as the magics it names. A card whose magic is unknown is simply not playable.
    fn resolve_hand(&self, card_list: &[i64]) -> Vec<MagicRef> {
        let mut hand = Vec::new();
        // LinkedHashSet: first occurrence order, duplicates dropped
        let mut seen: Vec<i64> = Vec::new();
        for magic_id in card_list {
            if seen.contains(magic_id) {
                continue;
            }
            seen.push(*magic_id);
            if let Some(magic) = self.magic_catalog.get_magic(*magic_id) {
                hand.push(magic);
            }
        }
        hand
    }

    /// `aimed_threats` are the threats where offensive spells should aim: led along their motion
    /// when the bot leads its targets, otherwise the threats as observed.
    #[allow(clippy::too_many_arguments)]
    fn build_play(
        &self,
        magic: &MagicRef,
        cost: i32,
        aggression: f64,
        context: &ThinkContext<'_>,
        aimed_threats: &ThreatAssessment,
        units: Option<&UnitCatalogue>,
        enemies: &[BotVisibleObject],
    ) -> Option<ScoredPlay> {
        let counter_value = self.counter_value(magic.as_ref(), enemies, aggression);
        let spell_stats = context.spell_stats;
        let cast_range = spell_stats.cast_range(magic.as_ref());

        if !is_summon(magic.as_ref()) {
            let impact = blast_target_selector::best_impact(
                aimed_threats.threats(),
                context.player_pos,
                cast_range,
                spell_stats.blast_radius(magic.as_ref()),
                spell_stats.damage_per_target(magic.as_ref()),
            )?;
            let value = impact.expected_damage
                + KILL_TEMPO_BONUS * impact.lethal_count as f64
                + counter_value;
            return Some(context.scored(
                magic,
                impact.center,
                cost,
                value / cost as f64,
                VALUE_RULE,
                format!(
                    "Best offensive value covers {} target(s) with expected damage {}.",
                    impact.covered_count,
                    java_double_to_string(impact.expected_damage)
                ),
            ));
        }

        let threats = context.threats;
        let value = self.summon_value(magic.as_ref(), cost, units)
            * (1.0 + DEFENSE_URGENCY_WEIGHT * threats.pressure())
            + counter_value;
        let target = placement_planner::plan_with_options(
            context.player_pos,
            cast_range,
            context.bot_side,
            threats,
            self.placement_options(magic.as_ref(), units),
            &mut **context.random(),
        );
        Some(context.scored(
            magic,
            target,
            cost,
            value / cost as f64,
            VALUE_RULE,
            format!(
                "Best placement value for current defensive pressure {}.",
                java_double_to_string(threats.pressure())
            ),
        ))
    }

    /// What one cast of this summon is worth before urgency and counters.
    ///
    /// Without [`BotCapability::SummonStrength`] every summon is worth the same, so once the score
    /// is divided by cost the cheapest always wins. With it, a summon is worth what the average
    /// summon is, scaled by how much more it costs and by how much more combat power it buys per
    /// mana. An average summon of any price then scores the same per mana as any other, and only
    /// buying more or less fight for the mana moves it.
    fn summon_value(&self, magic: &dyn BotMagic, cost: i32, units: Option<&UnitCatalogue>) -> f64 {
        let Some(units) = units.filter(|units| {
            self.skill.has(BotCapability::SummonStrength) && units.average_summon_cost() > 0.0
        }) else {
            return PLACEMENT_VALUE_PER_CAST;
        };
        PLACEMENT_VALUE_PER_CAST
            * (cost as f64 / units.average_summon_cost())
            * units.relative_efficiency(magic, cost)
    }

    fn placement_options(&self, magic: &dyn BotMagic, units: Option<&UnitCatalogue>) -> Options {
        let ranged = self.skill.has(BotCapability::RolePlacement)
            && units.is_some_and(|units| units.summons_ranged(magic));
        Options::new(self.skill.has(BotCapability::StrongestLane), ranged)
    }

    fn deck_profile(&self, spell_stats: &BotSpellStats) -> DeckProfile {
        *self.deck_profile.get_or_init(|| {
            DeckProfile::of(
                &(self.deck_cards)(),
                self.magic_catalog.as_ref(),
                spell_stats,
            )
        })
    }

    fn lead_seconds(&self) -> f64 {
        self.persona.normalized_thinking_time_ms() as f64 / 1000.0 + CAST_RESOLUTION_SECONDS
    }

    fn needs_unit_catalogue(&self) -> bool {
        self.skill.has(BotCapability::SummonStrength)
            || self.skill.has(BotCapability::ThreatStrength)
            || self.skill.has(BotCapability::RolePlacement)
    }

    /// The counter term, in whichever direction this persona's aggression asks for.
    ///
    /// A positive aggression scores how much the magic beats the enemy board, which is what
    /// every ordinary bot wants. A negative one scores how much the enemy board beats the magic
    /// and adds it with the same sign, so the play the enemy answers best ranks highest. That is
    /// the hospitality bot: it keeps committing real units, and the units it commits lose to
    /// what is already on the field. Simply ranking low on the attacking direction would not do
    /// it - "does not beat them" is satisfied by any irrelevant play, including standing still.
    fn counter_value(
        &self,
        magic: &dyn BotMagic,
        enemies: &[BotVisibleObject],
        aggression: f64,
    ) -> f64 {
        if aggression == 0.0 {
            return 0.0;
        }
        let matchup = if aggression > 0.0 {
            self.counter_evaluator.evaluate(magic, enemies)
        } else {
            self.counter_evaluator
                .evaluate_vulnerability(magic, enemies)
        };
        matchup * aggression.abs() * COUNTER_WEIGHT
    }

    /// The counter aggression to score this tick with. Ordinary personas use the value stored on
    /// them; the hospitality bot has its value chosen per cast from the state of the board, which
    /// is how "lose to what is already summoned" is expressed without ever skipping a cast.
    fn aggression(&self, bot_eye: &BotEye, threats: &ThreatAssessment, bot_side: Master) -> f64 {
        let Some(director) = &self.hospitality_director else {
            return self.persona.normalized_counter_aggression();
        };
        let enemy_side = bot_side_util::get_enemy_side(bot_side);
        let player_units = count_units(bot_eye, enemy_side);
        let bot_units = count_units(bot_eye, bot_side);
        let aggression = director.aggression(player_units, bot_units, threats.pressure());
        debug!(
            "[Bot {:?}] Hospitality aggression={} (player units={}, own units={}, pressure={})",
            bot_side,
            aggression,
            player_units,
            bot_units,
            threats.pressure()
        );
        aggression
    }
}

/// The better card to keep mana for instead of casting `chosen`, if there is one.
///
/// Only while calm and not overdue, and only for a card the bot can actually pay for in full: mana
/// stops at its maximum, so waiting for a card that costs more would wait forever. Since the card
/// costs more than the bot has and no more than the cap, waiting can never run the mana into the
/// cap and waste the charge either.
fn saving_for(
    chosen: &ScoredPlay,
    candidates: Vec<ScoredPlay>,
    pressure: f64,
    overdue: bool,
) -> Option<ScoredPlay> {
    if overdue || candidates.is_empty() || pressure >= CALM_PRESSURE {
        return None;
    }
    scored_play::best_score(
        candidates
            .into_iter()
            .filter(|candidate| candidate.score > chosen.score * SAVE_MARGIN)
            .collect(),
    )
}

/// Whether every hand slot is taken. A card leaves the hand only when it is played, and a slot
/// draws the next card only once it is free, so holding cards back with a full hand stops the
/// draw. Measured on the Skies deck: saving for thunder_bird_swarm instead of casting wind_totem
/// kept totems in hand, the bot cast chain_lightning at the enemy base 8 times a game instead of
/// 12, and won 5 of 24 instead of 16.
fn hand_full(card_list: &[i64]) -> bool {
    card_list.len() >= MAX_CARD_NUM
}

/// Most the bot can ever hold, or 0 when the parameters do not say, which disables saving.
fn max_mana(parameters: &Parameters) -> i32 {
    parameters.get_value_or_default(GameObjectKey::Player, ParameterKey::MaxMana, 0.0) as i32
}

/// A magic that leaves a body on the field builds the bot's own board; everything else lands on a
/// target. The summoning declaration is the same one the board pricing reads, so the two never
/// disagree about what a summon is.
fn is_summon(magic: &dyn BotMagic) -> bool {
    magic.summoning().is_some()
}

/// Bodies on the field for one side. The player core is not a body anyone summoned.
fn count_units(bot_eye: &BotEye, side: Master) -> i32 {
    bot_eye
        .game_object_list
        .iter()
        .filter(|object| {
            object.master == side && object.r#type != PrefabType::Player && object.targetable
        })
        .count() as i32
}

/// Every candidate already carries exactly one tier-scaled random perturbation.
fn choose_play(plays: Vec<ScoredPlay>) -> ScoredPlay {
    scored_play::best_noisy(plays).expect("choose_play is only called with a candidate")
}

/// `Double.toString`, for the explanation strings that reach the client: `20.0`, not `20`, and
/// `1.0E7` once the value leaves `[1e-3, 1e7)`.
pub(crate) fn java_double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let magnitude = value.abs();
    if magnitude == 0.0 || (1e-3..1e7).contains(&magnitude) {
        return format!("{value:?}");
    }
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` always has an exponent");
    let mantissa = if mantissa.contains('.') {
        mantissa.to_string()
    } else {
        format!("{mantissa}.0")
    };
    format!("{mantissa}E{exponent}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::bot::bot_magic::BotMagicKind;
    use crate::game::domain::bot::bot_persona::{BotBrainType, BotTemperament};
    use crate::game::domain::bot::bot_spell_stats::test_support::TestMagic;
    use crate::game::domain::bot::{mob_cluster_combo_rule, seed_spirit_combo_rule};
    use crate::game::domain::parameters::MapParameterSource;
    use std::collections::HashMap;

    // ---- fixtures (BotBrainTestFixtures) ----

    /// One enemy body on the field, so the brain has something to score a matchup against.
    fn enemy_unit() -> BotVisibleObject {
        BotVisibleObject {
            id: 1,
            master: Master::RightPlayer,
            r#type: PrefabType::FireSpirit,
            position: Vector3::new(0.0, 0.0, 0.0),
            hp: 10,
            mob: true,
            targetable: true,
        }
    }

    fn visible(
        id: i32,
        master: Master,
        prefab: PrefabType,
        position: Vector3,
        mob: bool,
    ) -> BotVisibleObject {
        BotVisibleObject {
            id,
            master,
            r#type: prefab,
            position,
            hp: 10,
            mob,
            targetable: true,
        }
    }

    struct FakeCatalog {
        by_id: HashMap<i64, MagicRef>,
        all: Vec<MagicRef>,
    }

    impl FakeCatalog {
        fn new(known: Vec<TestMagic>, all: Vec<TestMagic>) -> Self {
            Self {
                by_id: known
                    .into_iter()
                    .map(|magic| (magic.id, Arc::new(magic) as MagicRef))
                    .collect(),
                all: all
                    .into_iter()
                    .map(|magic| Arc::new(magic) as MagicRef)
                    .collect(),
            }
        }
    }

    impl BotMagicCatalog for FakeCatalog {
        fn get_magic(&self, magic_id: i64) -> Option<MagicRef> {
            self.by_id.get(&magic_id).cloned()
        }
        fn get_all_magics(&self) -> Vec<MagicRef> {
            self.all.clone()
        }
    }

    /// A counter evaluator with a fixed answer per magic id, in both directions, that also
    /// remembers how often it was asked.
    #[derive(Default)]
    struct FakeScorer {
        attacking: HashMap<i64, f64>,
        defending: HashMap<i64, f64>,
        asked: Mutex<i32>,
    }

    impl BotCounterScorer for FakeScorer {
        fn evaluate(&self, magic: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
            *self.asked.lock().unwrap() += 1;
            self.attacking.get(&magic.id()).copied().unwrap_or(0.0)
        }
        fn evaluate_vulnerability(&self, magic: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
            *self.asked.lock().unwrap() += 1;
            self.defending.get(&magic.id()).copied().unwrap_or(0.0)
        }
    }

    fn parameters(source: MapParameterSource) -> Parameters {
        Parameters::new(Arc::new(source))
    }

    fn persona(tier: BotTier, counter_aggression: f64, hospitality: bool) -> BotPersona {
        BotPersona {
            user_id: -1,
            name: "Test".to_string(),
            tier,
            thinking_time_ms: 0,
            reaction_interval_frames: 1,
            counter_aggression,
            enabled: true,
            hospitality,
            temperament: BotTemperament::Warm,
            brain_type: BotBrainType::Rule,
            llm_model: None,
        }
    }

    // ELITE keeps the noise amplitude at 0, so the ranking is never thrown away and the
    // assertion is about the score rather than about a coin flip.
    fn elite(counter_aggression: f64) -> BotPersona {
        persona(BotTier::Elite, counter_aggression, false)
    }

    fn hospitality() -> BotPersona {
        persona(BotTier::Hospitality, -1.0, true)
    }

    fn eye(hand: &[i64]) -> BotEye {
        BotEye::new(vec![enemy_unit()], hand.to_vec(), 100, 100)
    }

    // ---- BotBrainTest ----

    const FAVOURABLE: i64 = 1;
    const LOSING: i64 = 2;
    const SHOT: i64 = 3;
    const ENEMY_BOARD: i64 = 4;

    fn known_magics() -> Vec<TestMagic> {
        vec![
            TestMagic::summon(FAVOURABLE, "favourable", PrefabType::FireSpirit, 1),
            TestMagic::summon(LOSING, "losing", PrefabType::FireSpirit, 1),
            TestMagic::offensive(SHOT, "shot"),
            // 적 필드에 서 있는 유닛의 값을 정하는 마법. 봇이 낼 수 있는 5마나짜리보다 비싸야
            // "필드보다 싼 것만 낸다" 규칙이 후보를 남긴다.
            TestMagic::summon(ENEMY_BOARD, "enemy_board", PrefabType::FireSpirit, 1),
        ]
    }

    fn base_costs() -> MapParameterSource {
        MapParameterSource::new()
            .with("favourable", "mana_cost", 5.0)
            .with("losing", "mana_cost", 5.0)
            .with("shot", "mana_cost", 5.0)
            .with("enemy_board", "mana_cost", 25.0)
    }

    fn scorer() -> Arc<FakeScorer> {
        Arc::new(FakeScorer {
            attacking: HashMap::from([(FAVOURABLE, 10.0), (LOSING, 0.0)]),
            defending: HashMap::from([(FAVOURABLE, 0.0), (LOSING, 10.0)]),
            asked: Mutex::new(0),
        })
    }

    /// `priceEnemyBoardWith`: the one magic the catalogue lists as summoning the enemy unit.
    fn brain(persona: BotPersona, pricing: TestMagic, scorer: Arc<FakeScorer>) -> BotBrain {
        let catalog = Arc::new(FakeCatalog::new(known_magics(), vec![pricing]));
        BotBrain::with_random(catalog, scorer, persona, 0.5, Box::new(JavaRandom::new(1)))
    }

    fn pricing_magic() -> TestMagic {
        TestMagic::summon(ENEMY_BOARD, "enemy_board", PrefabType::FireSpirit, 1)
    }

    #[test]
    fn positive_aggression_picks_the_play_that_beats_the_field() {
        let brain = brain(elite(1.0), pricing_magic(), scorer());

        let decision = brain
            .think(
                &eye(&[FAVOURABLE, LOSING]),
                &parameters(base_costs()),
                Master::LeftPlayer,
            )
            .unwrap();

        assert_eq!(decision.magic_id, FAVOURABLE);
    }

    #[test]
    fn negative_aggression_picks_the_play_the_field_answers_best() {
        let brain = brain(elite(-1.0), pricing_magic(), scorer());

        let decision = brain
            .think(
                &eye(&[FAVOURABLE, LOSING]),
                &parameters(base_costs()),
                Master::LeftPlayer,
            )
            .unwrap();

        assert_eq!(decision.magic_id, LOSING);
    }

    // A bot that is meant to lose still commits a unit every time. Choosing nothing, or choosing
    // something irrelevant, is what reads to the player as being humoured.
    #[test]
    fn negative_aggression_still_casts() {
        let brain = brain(elite(-1.0), pricing_magic(), scorer());

        assert!(
            brain
                .think(
                    &eye(&[FAVOURABLE, LOSING]),
                    &parameters(base_costs()),
                    Master::LeftPlayer
                )
                .is_some()
        );
    }

    #[test]
    fn neutral_aggression_asks_for_neither_direction() {
        let scorer = scorer();
        let brain = brain(elite(0.0), pricing_magic(), scorer.clone());

        brain.think(
            &eye(&[FAVOURABLE, LOSING]),
            &parameters(base_costs()),
            Master::LeftPlayer,
        );

        assert_eq!(*scorer.asked.lock().unwrap(), 0);
    }

    // The hospitality bot's deck cannot hold anything but summons, but a hand is dealt from a
    // deck rather than fixed by it, so the code filter is what actually holds the rule.
    #[test]
    fn hospitality_never_casts_a_non_summon() {
        let brain = brain(hospitality(), pricing_magic(), scorer());

        let decision = brain
            .think(
                &eye(&[SHOT, LOSING]),
                &parameters(base_costs()),
                Master::LeftPlayer,
            )
            .unwrap();

        assert_eq!(decision.magic_id, LOSING);
    }

    // Its stored aggression is overridden per cast by the board state, so an unfavourable
    // persona value cannot make it start playing to win.
    #[test]
    fn hospitality_prefers_the_play_the_field_answers_even_with_a_positive_persona_value() {
        let brain = brain(
            persona(BotTier::Hospitality, 1.0, true),
            pricing_magic(),
            scorer(),
        );

        let decision = brain
            .think(
                &eye(&[FAVOURABLE, LOSING]),
                &parameters(base_costs()),
                Master::LeftPlayer,
            )
            .unwrap();

        assert_eq!(decision.magic_id, LOSING);
    }

    // 핵심 규칙. 플레이어 필드가 25마나짜리 하나뿐이면 진행도 0.5 기준 허용치는 12이고, 25마나짜리
    // 소환은 후보에서 빠지고 5마나짜리만 남는다.
    #[test]
    fn hospitality_only_casts_summons_cheaper_than_the_enemy_board() {
        let mut known = known_magics();
        known.push(TestMagic::summon(5, "too_big", PrefabType::FireSpirit, 1));
        let catalog = Arc::new(FakeCatalog::new(known, vec![pricing_magic()]));
        let brain = BotBrain::with_random(
            catalog,
            scorer(),
            hospitality(),
            0.5,
            Box::new(JavaRandom::new(1)),
        );
        let parameters = parameters(base_costs().with("too_big", "mana_cost", 25.0));

        let decision = brain
            .think(&eye(&[5, LOSING]), &parameters, Master::LeftPlayer)
            .unwrap();

        assert_eq!(decision.magic_id, LOSING);
    }

    // 규칙을 지킬 수 없으면 소환하지 않는다. 데드라인이 지났어도 마찬가지다. 플레이어보다 센 것을
    // 한 번 내놓는 순간 접대는 실패하고, 그건 잠깐 조용한 것보다 나쁘다.
    #[test]
    fn hospitality_refuses_to_summon_when_nothing_stays_under_the_board() {
        let brain = brain(
            hospitality(),
            TestMagic::summon(LOSING, "losing", PrefabType::FireSpirit, 1),
            scorer(),
        );

        assert!(
            brain
                .think_overdue(
                    &eye(&[FAVOURABLE, LOSING]),
                    &parameters(base_costs()),
                    Master::LeftPlayer,
                    true
                )
                .is_none()
        );
    }

    // 일반 봇은 이 규칙과 무관하다. 이기려는 봇이 상대 필드보다 싸게만 낼 이유가 없다.
    #[test]
    fn ordinary_tiers_ignore_the_enemy_board_cap() {
        let brain = brain(
            elite(1.0),
            TestMagic::summon(LOSING, "losing", PrefabType::FireSpirit, 1),
            scorer(),
        );

        let decision = brain
            .think(
                &eye(&[FAVOURABLE, LOSING]),
                &parameters(base_costs()),
                Master::LeftPlayer,
            )
            .unwrap();

        assert_eq!(decision.magic_id, FAVOURABLE);
    }

    // 스웜 하나가 다섯 마리를 내놓으면 한 마리 값은 시전 비용의 5분의 1이다. 그러지 않으면 같은
    // 소환이 필드 위에서 다섯 배로 계산돼, 봇이 훨씬 센 것을 내도 되는 것처럼 보인다.
    #[test]
    fn a_swarm_body_is_worth_its_share_of_the_cast() {
        // 적 보드가 25가 아니라 5로 계산되므로 5마나짜리 소환도 규칙을 지키지 못한다.
        let mut known = known_magics();
        known.push(TestMagic::summon(6, "swarm", PrefabType::FireSpirit, 5));
        let catalog = Arc::new(FakeCatalog::new(
            known,
            vec![TestMagic::summon(6, "swarm", PrefabType::FireSpirit, 5)],
        ));
        let brain = BotBrain::with_random(
            catalog,
            scorer(),
            hospitality(),
            0.5,
            Box::new(JavaRandom::new(1)),
        );
        let parameters = parameters(base_costs().with("swarm", "mana_cost", 25.0));

        assert!(
            brain
                .think_overdue(
                    &eye(&[FAVOURABLE, LOSING]),
                    &parameters,
                    Master::LeftPlayer,
                    true
                )
                .is_none()
        );
    }

    // Holding for mana is right for a bot that is trying to win and wrong for one that has been
    // quiet too long. A card is one magic now, so when nothing in hand is affordable there is
    // nothing cheaper to cycle into either: waiting is the only move left, deadline or not.
    #[test]
    fn holds_for_mana_when_nothing_in_hand_is_affordable() {
        let brain = brain(hospitality(), pricing_magic(), scorer());
        let parameters = parameters(base_costs().with("favourable", "mana_cost", 200.0).with(
            "losing",
            "mana_cost",
            200.0,
        ));

        assert!(
            brain
                .think_overdue(
                    &eye(&[FAVOURABLE, LOSING]),
                    &parameters,
                    Master::LeftPlayer,
                    true
                )
                .is_none()
        );
    }

    // An offensive card with an empty field scores no target. Standing on it reads as going easy
    // on the player, so once overdue the bot spends the cheapest affordable card anyway.
    #[test]
    fn spends_a_card_when_overdue_and_nothing_scored_a_target() {
        let brain = brain(elite(0.0), pricing_magic(), scorer());
        let empty_field = BotEye::new(vec![], vec![SHOT], 100, 100);

        let decision = brain
            .think_overdue(
                &empty_field,
                &parameters(base_costs()),
                Master::LeftPlayer,
                true,
            )
            .unwrap();

        assert_eq!(decision.rule_id, CYCLE_RULE);
        assert_eq!(decision.magic_id, SHOT);
    }

    #[test]
    fn waits_when_not_overdue_and_nothing_scored_a_target() {
        let brain = brain(elite(0.0), pricing_magic(), scorer());
        let empty_field = BotEye::new(vec![], vec![SHOT], 100, 100);

        assert!(
            brain
                .think(&empty_field, &parameters(base_costs()), Master::LeftPlayer)
                .is_none()
        );
    }

    #[test]
    fn an_empty_hand_or_unknown_cards_decide_nothing() {
        let brain = brain(elite(1.0), pricing_magic(), scorer());

        assert!(
            brain
                .think(&eye(&[]), &parameters(base_costs()), Master::LeftPlayer)
                .is_none()
        );
        assert!(
            brain
                .think(&eye(&[99]), &parameters(base_costs()), Master::LeftPlayer)
                .is_none()
        );
    }

    // ---- BotBrainComboTest ----

    fn combo_parameters() -> Parameters {
        let mut source = MapParameterSource::new();
        for name in ["vine_toss", "water_explosion", "wind_explosion"] {
            source.insert(name, "mana_cost", 1.0);
            source.insert(name, "range", 20.0);
            source.insert(name, "radius", 1.0);
            source.insert(name, "damage", 10.0);
        }
        parameters(source)
    }

    fn combo_brain(tier: BotTier, hand: Vec<TestMagic>) -> BotBrain {
        let ids: Vec<(i64, String, BotMagicKind, String)> = hand
            .iter()
            .map(|magic| {
                (
                    magic.id,
                    magic.name.clone(),
                    magic.kind,
                    magic.class_name.clone(),
                )
            })
            .collect();
        let again = |ids: &[(i64, String, BotMagicKind, String)]| -> Vec<TestMagic> {
            ids.iter()
                .map(|(id, name, kind, class)| TestMagic::of_kind(*id, name, *kind, class))
                .collect()
        };
        let catalog = Arc::new(FakeCatalog::new(again(&ids), again(&ids)));
        let scorer = Arc::new(FakeScorer::default());
        BotBrain::new(catalog, scorer, persona(tier, 0.0, false))
    }

    #[test]
    fn seed_spirit_combo_precedes_the_existing_value_decision() {
        let vine_toss = TestMagic::of_kind(1, "vine_toss", BotMagicKind::VineToss, "VineTossMagic");
        let water = TestMagic::of_kind(
            2,
            "water_explosion",
            BotMagicKind::Explosion,
            "WaterExplosionMagic",
        );
        let brain = combo_brain(BotTier::Elite, vec![vine_toss, water]);
        let seed_position = Vector3::new(4.0, 0.0, 5.0);
        let eye = BotEye::new(
            vec![
                visible(
                    1,
                    Master::LeftPlayer,
                    PrefabType::SeedSpirit,
                    seed_position,
                    true,
                ),
                visible(
                    2,
                    Master::RightPlayer,
                    PrefabType::WaterSlime,
                    Vector3::new(6.0, 0.0, 4.0),
                    true,
                ),
                visible(
                    3,
                    Master::RightPlayer,
                    PrefabType::WaterSlime,
                    Vector3::new(6.0, 0.0, 5.0),
                    true,
                ),
                visible(
                    4,
                    Master::RightPlayer,
                    PrefabType::WaterSlime,
                    Vector3::new(6.0, 0.0, 6.0),
                    true,
                ),
            ],
            vec![1, 2],
            20,
            100,
        );

        let decision = brain
            .think_seeded(
                &eye,
                &combo_parameters(),
                Master::LeftPlayer,
                &mut JavaRandom::new(1),
            )
            .unwrap();

        assert_eq!(decision.rule_id, seed_spirit_combo_rule::RULE_ID);
        assert_eq!(decision.magic_id, 1);
        assert_eq!(decision.target, seed_position);
    }

    #[test]
    fn explosion_combo_targets_the_average_of_three_nearby_enemy_mobs() {
        let water = TestMagic::of_kind(
            2,
            "water_explosion",
            BotMagicKind::Explosion,
            "WaterExplosionMagic",
        );
        let brain = combo_brain(BotTier::Elite, vec![water]);
        let eye = BotEye::new(
            vec![
                visible(
                    2,
                    Master::RightPlayer,
                    PrefabType::WaterSlime,
                    Vector3::new(5.0, 0.0, 4.0),
                    true,
                ),
                visible(
                    3,
                    Master::RightPlayer,
                    PrefabType::WaterSlime,
                    Vector3::new(5.0, 0.0, 5.0),
                    true,
                ),
                visible(
                    4,
                    Master::RightPlayer,
                    PrefabType::WaterSlime,
                    Vector3::new(5.0, 0.0, 6.0),
                    true,
                ),
            ],
            vec![2],
            20,
            100,
        );

        let decision = brain
            .think_seeded(
                &eye,
                &combo_parameters(),
                Master::LeftPlayer,
                &mut JavaRandom::new(1),
            )
            .unwrap();

        assert_eq!(decision.rule_id, mob_cluster_combo_rule::RULE_ID);
        assert_eq!(decision.target, Vector3::new(5.0, 0.0, 5.0));
        assert!(decision.reason.contains("3 enemy mobs"));
    }

    /// Counts the draws, always answering 0.5 (Java's `CountingRandom`).
    struct CountingRandom {
        next_double_calls: i32,
    }

    impl RandomGenerator for CountingRandom {
        fn next_int(&mut self) -> i32 {
            0
        }
        fn next_long(&mut self) -> i64 {
            0
        }
        fn next_double(&mut self) -> f64 {
            self.next_double_calls += 1;
            0.5
        }
    }

    #[test]
    fn applies_tier_noise_exactly_once_per_scored_candidate() {
        let water = TestMagic::of_kind(
            2,
            "water_explosion",
            BotMagicKind::Explosion,
            "WaterExplosionMagic",
        );
        let wind = TestMagic::of_kind(
            3,
            "wind_explosion",
            BotMagicKind::Explosion,
            "WindExplosionMagic",
        );
        let brain = combo_brain(BotTier::Beginner, vec![water, wind]);
        let eye = BotEye::new(
            vec![visible(
                2,
                Master::RightPlayer,
                PrefabType::WaterSlime,
                Vector3::new(5.0, 0.0, 5.0),
                true,
            )],
            vec![2, 3],
            20,
            100,
        );
        let mut random = CountingRandom {
            next_double_calls: 0,
        };

        let decision =
            brain.think_seeded(&eye, &combo_parameters(), Master::LeftPlayer, &mut random);

        assert!(decision.is_some());
        assert_eq!(random.next_double_calls, 2);
    }

    #[test]
    fn a_seeded_generator_makes_the_noisy_choice_repeatable() {
        let brain = |seed| {
            let catalog = Arc::new(FakeCatalog::new(known_magics(), vec![pricing_magic()]));
            BotBrain::with_random(
                catalog,
                scorer(),
                persona(BotTier::Intro, 1.0, false),
                0.5,
                Box::new(JavaRandom::new(seed)),
            )
        };
        let hand = eye(&[FAVOURABLE, LOSING, SHOT]);
        let parameters = parameters(base_costs());

        let first = brain(77).think(&hand, &parameters, Master::LeftPlayer);
        let second = brain(77).think(&hand, &parameters, Master::LeftPlayer);

        assert!(first.is_some());
        assert_eq!(first, second);
    }

    #[test]
    fn renders_doubles_the_way_java_does() {
        assert_eq!(java_double_to_string(20.0), "20.0");
        assert_eq!(java_double_to_string(0.25), "0.25");
        assert_eq!(java_double_to_string(0.0), "0.0");
        assert_eq!(java_double_to_string(1.0e7), "1.0E7");
        assert_eq!(java_double_to_string(1.5e-4), "1.5E-4");
        assert_eq!(java_double_to_string(123_456.789), "123456.789");
    }
}

/// Shared by the capability and game plan tests: every case runs with zero noise, so what is
/// asserted is the score and not a coin flip.
#[cfg(test)]
mod skill_fixtures {
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::bot::bot_persona::{BotBrainType, BotTemperament};
    use crate::game::domain::bot::bot_spell_stats::test_support::{TestCatalog, TestMagic};
    use crate::game::domain::parameters::MapParameterSource;

    pub struct NoCounters;

    impl BotCounterScorer for NoCounters {
        fn evaluate(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
            0.0
        }
        fn evaluate_vulnerability(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
            0.0
        }
    }

    /// Java's mocked `Parameters` over a value map, and the mocked parser with the magics it
    /// knows.
    pub struct Fixture {
        pub values: MapParameterSource,
        pub magics: Vec<TestMagic>,
    }

    impl Fixture {
        pub fn new() -> Self {
            Self {
                values: MapParameterSource::new(),
                magics: Vec::new(),
            }
        }

        pub fn put(&mut self, game_object: &str, parameter: &str, value: f64) {
            self.values.insert(game_object, parameter, value);
        }

        pub fn summon(&mut self, id: i64, name: &str, prefab: PrefabType, cost: f64) -> i64 {
            self.magics.push(TestMagic::summon(id, name, prefab, 1));
            self.put(name, "mana_cost", cost);
            self.put(name, "range", 10.0);
            id
        }

        pub fn offensive(&mut self, id: i64, name: &str, cost: f64, damage: f64) -> i64 {
            self.magics.push(TestMagic::offensive(id, name));
            self.put(name, "mana_cost", cost);
            self.put(name, "range", 20.0);
            self.put(name, "radius", 1.0);
            if damage > 0.0 {
                self.put(name, "damage", damage);
            }
            id
        }

        /// Hands the magics and values over; the brain and the parameters read them from here
        /// on.
        pub fn build(self) -> (Arc<TestCatalog>, Parameters) {
            (
                Arc::new(TestCatalog::new(self.magics)),
                Parameters::new(Arc::new(self.values)),
            )
        }
    }

    pub fn brain(catalog: &Arc<TestCatalog>, skill: BotSkill, deck: Vec<i64>) -> BotBrain {
        let persona = BotPersona {
            user_id: -1,
            name: "Test".to_string(),
            tier: BotTier::Elite,
            thinking_time_ms: 0,
            reaction_interval_frames: 1,
            counter_aggression: 0.0,
            enabled: true,
            hospitality: false,
            temperament: BotTemperament::Warm,
            brain_type: BotBrainType::Rule,
            llm_model: None,
        };
        BotBrain::with_skill(
            catalog.clone(),
            Arc::new(NoCounters),
            persona,
            hospitality_director::DEFAULT_BOARD_SHARE,
            skill,
            Arc::new(move || deck.clone()),
            Box::new(JavaRandom::new(1)),
        )
    }

    pub fn skill(capabilities: &[BotCapability]) -> BotSkill {
        BotSkill::new(0.0, capabilities.iter().copied())
    }

    pub fn object(
        id: i32,
        master: Master,
        prefab: PrefabType,
        position: Vector3,
        hp: i32,
        mob: bool,
    ) -> BotVisibleObject {
        BotVisibleObject {
            id,
            master,
            r#type: prefab,
            position,
            hp,
            mob,
            targetable: true,
        }
    }
}

// BotBrainCapabilityTest: each capability changes the decision it is about, and only when the
// bot has it.
#[cfg(test)]
mod capability_tests {
    use super::skill_fixtures::{Fixture, brain, object, skill};
    use super::*;
    use crate::game::domain::bot::bot_spell_stats::test_support::TestCatalog;
    use crate::game::domain::bot::lethal_rule;

    const ENEMY_CORE: Vector3 = Vector3::new(17.0, 0.0, 5.0);

    fn enemy_core() -> BotVisibleObject {
        object(
            100,
            Master::RightPlayer,
            PrefabType::Player,
            ENEMY_CORE,
            6,
            false,
        )
    }

    // Beyond the pressure horizon, so the bot is calm.
    fn distant_enemy(hp: i32) -> BotVisibleObject {
        object(
            7,
            Master::RightPlayer,
            PrefabType::FireSpirit,
            Vector3::new(15.0, 0.0, 5.0),
            hp,
            true,
        )
    }

    fn walker(position: Vector3) -> BotVisibleObject {
        object(
            7,
            Master::RightPlayer,
            PrefabType::FireSpirit,
            position,
            10,
            true,
        )
    }

    fn id(decision: Option<InputDecision>) -> i64 {
        decision.expect("a decision").magic_id
    }

    // 소환 가치가 고정이면 비용으로 나누는 순간 가장 싼 소환이 항상 이긴다.
    #[test]
    fn summon_strength_picks_the_summon_that_buys_more_fight_per_mana() {
        let mut fixture = Fixture::new();
        let cheap = fixture.summon(1, "cheap", PrefabType::FireSpirit, 3.0);
        let big = fixture.summon(2, "big", PrefabType::WaterSlime, 9.0);
        fixture.put("fire_spirit", "hp", 10.0);
        fixture.put("fire_spirit", "damage", 10.0);
        fixture.put("water_slime", "hp", 160.0);
        fixture.put("water_slime", "damage", 10.0);
        let (catalog, parameters) = fixture.build();
        let eye = BotEye::new(vec![], vec![cheap, big], 20, 100);

        assert_eq!(
            id(brain(&catalog, skill(&[]), vec![]).think(&eye, &parameters, Master::LeftPlayer)),
            cheap
        );
        assert_eq!(
            id(
                brain(&catalog, skill(&[BotCapability::SummonStrength]), vec![]).think(
                    &eye,
                    &parameters,
                    Master::LeftPlayer
                )
            ),
            big
        );
    }

    #[test]
    fn lethal_finishes_the_enemy_player_before_anything_else() {
        let mut fixture = Fixture::new();
        let finisher = fixture.offensive(1, "finisher", 4.0, 6.0);
        let cheap_summon = fixture.summon(2, "cheap_summon", PrefabType::FireSpirit, 1.0);
        let (catalog, parameters) = fixture.build();
        let eye = BotEye::new(vec![enemy_core()], vec![finisher, cheap_summon], 20, 6);

        let without = brain(&catalog, skill(&[]), vec![])
            .think(&eye, &parameters, Master::LeftPlayer)
            .unwrap();
        let with = brain(&catalog, skill(&[BotCapability::Lethal]), vec![])
            .think(&eye, &parameters, Master::LeftPlayer)
            .unwrap();

        assert_eq!(without.magic_id, cheap_summon);
        assert_eq!(with.rule_id, lethal_rule::RULE_ID);
        assert_eq!(with.magic_id, finisher);
        assert_eq!(with.target, ENEMY_CORE);
        assert_eq!(with.reason, "finisher finishes the enemy player at 6 hp.");
    }

    // 파라미터에 피해량이 없으면 추정치로는 막타를 노리지 않는다.
    #[test]
    fn lethal_needs_a_damage_the_parameters_actually_state() {
        let mut fixture = Fixture::new();
        let guessed = fixture.offensive(1, "guessed", 4.0, 0.0);
        let (catalog, parameters) = fixture.build();
        let eye = BotEye::new(vec![enemy_core()], vec![guessed], 20, 1);

        let decision = brain(&catalog, skill(&[BotCapability::Lethal]), vec![])
            .think(&eye, &parameters, Master::LeftPlayer)
            .unwrap();

        assert_ne!(decision.rule_id, lethal_rule::RULE_ID);
    }

    fn small_and_blast(max_mana: f64) -> (Arc<TestCatalog>, Parameters, BotEye, i64) {
        let mut fixture = Fixture::new();
        fixture.put("player", "max_mana", max_mana);
        let small = fixture.summon(1, "small", PrefabType::FireSpirit, 4.0);
        let blast = fixture.offensive(2, "blast", 8.0, 40.0);
        let (catalog, parameters) = fixture.build();
        let eye = BotEye::new(vec![distant_enemy(40)], vec![small, blast], 4, 100);
        (catalog, parameters, eye, small)
    }

    #[test]
    fn mana_discipline_saves_for_a_clearly_better_card_while_calm() {
        let (catalog, parameters, eye, small) = small_and_blast(10.0);

        assert_eq!(
            id(brain(&catalog, skill(&[]), vec![]).think(&eye, &parameters, Master::LeftPlayer)),
            small
        );
        assert!(
            brain(&catalog, skill(&[BotCapability::ManaDiscipline]), vec![])
                .think(&eye, &parameters, Master::LeftPlayer)
                .is_none()
        );
    }

    #[test]
    fn mana_discipline_never_waits_for_a_card_the_bot_can_never_afford() {
        let (catalog, parameters, eye, small) = small_and_blast(6.0);

        assert_eq!(
            id(
                brain(&catalog, skill(&[BotCapability::ManaDiscipline]), vec![]).think(
                    &eye,
                    &parameters,
                    Master::LeftPlayer
                )
            ),
            small
        );
    }

    #[test]
    fn mana_discipline_does_not_hold_out_when_overdue() {
        let (catalog, parameters, eye, small) = small_and_blast(10.0);

        assert_eq!(
            id(
                brain(&catalog, skill(&[BotCapability::ManaDiscipline]), vec![]).think_overdue(
                    &eye,
                    &parameters,
                    Master::LeftPlayer,
                    true
                )
            ),
            small
        );
    }

    // 봇은 결정한 뒤 thinkingTime 만큼 기다렸다가 시전한다. 그동안 적은 계속 걷는다.
    #[test]
    fn lead_targeting_aims_where_a_moving_enemy_will_be() {
        let mut fixture = Fixture::new();
        let shot = fixture.offensive(1, "shot", 1.0, 5.0);
        let (catalog, parameters) = fixture.build();
        let leading = brain(&catalog, skill(&[BotCapability::LeadTargeting]), vec![]);
        let plain = brain(&catalog, skill(&[]), vec![]);

        let before = BotEye::with_observed_at(
            vec![walker(Vector3::new(10.0, 0.0, 5.0))],
            vec![shot],
            20,
            100,
            1.0,
        );
        let after = BotEye::with_observed_at(
            vec![walker(Vector3::new(9.0, 0.0, 5.0))],
            vec![shot],
            20,
            100,
            1.5,
        );
        leading.think(&before, &parameters, Master::LeftPlayer);
        plain.think(&before, &parameters, Master::LeftPlayer);

        let lead = (-2.0 * CAST_RESOLUTION_SECONDS) as f32;
        assert_eq!(
            leading
                .think(&after, &parameters, Master::LeftPlayer)
                .unwrap()
                .target,
            Vector3::new(9.0 + lead, 0.0, 5.0)
        );
        assert_eq!(
            plain
                .think(&after, &parameters, Master::LeftPlayer)
                .unwrap()
                .target,
            Vector3::new(9.0, 0.0, 5.0)
        );
    }
}

// BotBrainGamePlanTest: SummonRelevance and GamePlan, at zero noise. The magics carry real names,
// since CardRole knows a card by its name.
#[cfg(test)]
mod game_plan_tests {
    use super::skill_fixtures::{Fixture, brain, object, skill};
    use super::*;
    use crate::game::domain::bot::card_role::CardRole;

    fn fixture() -> Fixture {
        let mut fixture = Fixture::new();
        fixture.put("player", "max_mana", 120.0);
        fixture
    }

    fn enemy(prefab: PrefabType, position: Vector3) -> BotVisibleObject {
        object(7, Master::RightPlayer, prefab, position, 50, true)
    }

    fn id(decision: Option<InputDecision>) -> i64 {
        decision.expect("a decision").magic_id
    }

    #[test]
    fn an_anti_air_unit_waits_for_an_enemy_flyer() {
        let mut fixture = fixture();
        let wind_spirit = fixture.summon(1, "wind_spirit", PrefabType::WindSpirit, 15.0);
        fixture.put("thunder_bird", "spawn_height", 3.0);
        let (catalog, parameters) = fixture.build();
        let no_flyer = BotEye::new(vec![], vec![wind_spirit], 20, 1000);
        let flyer = BotEye::new(
            vec![enemy(PrefabType::ThunderBird, Vector3::new(14.0, 0.0, 5.0))],
            vec![wind_spirit],
            20,
            1000,
        );
        let relevance = || brain(&catalog, skill(&[BotCapability::SummonRelevance]), vec![]);

        assert_eq!(
            id(brain(&catalog, skill(&[]), vec![]).think(
                &no_flyer,
                &parameters,
                Master::LeftPlayer
            )),
            wind_spirit
        );
        assert!(
            relevance()
                .think(&no_flyer, &parameters, Master::LeftPlayer)
                .is_none()
        );
        assert_eq!(
            id(relevance().think(&flyer, &parameters, Master::LeftPlayer)),
            wind_spirit
        );
    }

    #[test]
    fn a_pusher_waits_for_an_enemy_on_our_half_and_mana_near_the_cap_still_goes_to_it() {
        let mut fixture = fixture();
        let totem = fixture.summon(1, "wind_totem", PrefabType::WindTotem, 15.0);
        let (catalog, parameters) = fixture.build();
        let far_enemy = BotEye::new(
            vec![enemy(PrefabType::FireSpirit, Vector3::new(15.0, 0.0, 5.0))],
            vec![totem],
            20,
            1000,
        );
        let near_enemy = BotEye::new(
            vec![enemy(PrefabType::FireSpirit, Vector3::new(6.0, 0.0, 5.0))],
            vec![totem],
            20,
            1000,
        );
        let full_mana = BotEye::new(vec![], vec![totem], 115, 1000);
        let brain = brain(&catalog, skill(&[BotCapability::SummonRelevance]), vec![]);

        assert!(
            brain
                .think(&far_enemy, &parameters, Master::LeftPlayer)
                .is_none()
        );
        assert_eq!(
            id(brain.think(&near_enemy, &parameters, Master::LeftPlayer)),
            totem
        );
        assert_eq!(
            id(brain.think(&full_mana, &parameters, Master::LeftPlayer)),
            totem
        );
    }

    #[test]
    fn a_full_hand_casts_a_useless_summon_to_free_its_slot() {
        let mut fixture = fixture();
        let wind_spirit = fixture.summon(1, "wind_spirit", PrefabType::WindSpirit, 15.0);
        let (catalog, parameters) = fixture.build();
        let full_hand = BotEye::new(vec![], vec![wind_spirit; 6], 20, 1000);

        assert_eq!(
            id(
                brain(&catalog, skill(&[BotCapability::SummonRelevance]), vec![]).think(
                    &full_hand,
                    &parameters,
                    Master::LeftPlayer
                )
            ),
            wind_spirit
        );
    }

    #[test]
    fn a_dear_fighter_in_hand_makes_the_bot_save_for_the_whole_wave() {
        let mut fixture = fixture();
        let ent = fixture.summon(1, "evil_ent", PrefabType::EvilEnt, 80.0);
        let embers = fixture.summon(2, "ember_spirit_swarm", PrefabType::FireSlime, 15.0);
        let (catalog, parameters) = fixture.build();
        let plain = brain(&catalog, skill(&[]), vec![]);
        let planner = brain(&catalog, skill(&[BotCapability::GamePlan]), vec![]);

        let short = BotEye::new(vec![], vec![ent, embers], 20, 1000);
        assert_eq!(
            id(plain.think(&short, &parameters, Master::LeftPlayer)),
            embers
        );
        assert!(
            planner
                .think(&short, &parameters, Master::LeftPlayer)
                .is_none(),
            "saving for 95"
        );

        let enough = BotEye::new(vec![], vec![ent, embers], 95, 1000);
        let first = planner
            .think(&enough, &parameters, Master::LeftPlayer)
            .unwrap();
        assert_eq!(first.rule_id, game_planner::WAVE_RULE);
        assert_eq!(first.magic_id, ent);
        assert_eq!(first.reason, "Releases a wave at mana 95: evil_ent.");
    }

    #[test]
    fn a_fighter_below_the_wave_cost_is_not_saved_for() {
        let mut fixture = fixture();
        let thunder_spirit = fixture.summon(1, "thunder_spirit", PrefabType::ThunderSpirit, 35.0);
        let (catalog, parameters) = fixture.build();
        let eye = BotEye::new(vec![], vec![thunder_spirit], 20, 1000);

        assert!(
            brain(&catalog, skill(&[BotCapability::GamePlan]), vec![])
                .think(&eye, &parameters, Master::LeftPlayer)
                .is_none(),
            "nothing affordable, and no plan holds it"
        );
        const { assert!(game_planner::WAVE_CARD_COST > 35) };
    }

    #[test]
    fn a_fighter_still_near_our_base_is_a_wave_the_next_fighter_joins() {
        let mut fixture = fixture();
        let ent = fixture.summon(1, "evil_ent", PrefabType::EvilEnt, 80.0);
        let embers = fixture.summon(2, "ember_spirit_swarm", PrefabType::FireSlime, 15.0);
        fixture.put("evil_ent", "speed", 1.0);
        let (catalog, parameters) = fixture.build();
        let staged = Vector3::new(4.0, 0.0, 6.0);
        let ours = object(
            30,
            Master::LeftPlayer,
            PrefabType::EvilEnt,
            staged,
            900,
            true,
        );
        let eye = BotEye::new(vec![ours], vec![ent, embers], 15, 1000);

        let joined = brain(&catalog, skill(&[BotCapability::GamePlan]), vec![])
            .think(&eye, &parameters, Master::LeftPlayer)
            .unwrap();

        assert_eq!(joined.rule_id, game_planner::WAVE_RULE);
        assert_eq!(joined.magic_id, embers);
        assert_eq!(joined.target, staged);
        assert_eq!(
            joined.reason,
            "Joins the wave forming near our base: ember_spirit_swarm."
        );
    }

    #[test]
    fn a_deck_without_enough_dear_fighters_never_saves() {
        let mut fixture = fixture();
        let ent = fixture.summon(1, "evil_ent", PrefabType::EvilEnt, 80.0);
        let embers = fixture.summon(2, "ember_spirit_swarm", PrefabType::FireSlime, 15.0);
        let (catalog, parameters) = fixture.build();
        let eye = BotEye::new(vec![], vec![ent, embers], 20, 1000);
        let one_ent = vec![ent, embers, embers, embers];
        let three_ents = vec![ent, ent, ent, embers];

        assert_eq!(
            id(
                brain(&catalog, skill(&[BotCapability::GamePlan]), one_ent).think(
                    &eye,
                    &parameters,
                    Master::LeftPlayer
                )
            ),
            embers,
            "one dear fighter in the deck: cast on sight"
        );
        assert!(
            brain(&catalog, skill(&[BotCapability::GamePlan]), three_ents)
                .think(&eye, &parameters, Master::LeftPlayer)
                .is_none(),
            "a deck built for waves saves"
        );
    }

    #[test]
    fn every_fighter_row_is_a_known_role() {
        assert_eq!(CardRole::of_name("wind_spirit"), Some(CardRole::AntiAir));
        assert_eq!(
            CardRole::of_name("thunder_bird_swarm"),
            Some(CardRole::Fighter)
        );
        assert_eq!(CardRole::of_name("no_such_magic"), None);
        assert_eq!(CardRole::table().len(), 44);
    }
}
