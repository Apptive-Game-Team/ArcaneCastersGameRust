//! Port of `J/game/domain/bot/BotBrain.java`.

use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use tracing::{debug, error, trace};

use crate::game::domain::bot::blast_target_selector;
use crate::game::domain::bot::board_value::BoardValue;
use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::bot::bot_magic::{BotMagic, BotMagicCatalog, BotMagicKind};
use crate::game::domain::bot::bot_persona::{BotPersona, BotTier};
use crate::game::domain::bot::bot_side_util;
use crate::game::domain::bot::bot_spell_stats::{BotSpellStats, UNKNOWN_MANA_COST};
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::hospitality_director::{self, HospitalityDirector};
use crate::game::domain::bot::placement_planner;
use crate::game::domain::bot::threat_assessment::ThreatAssessment;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameters::Parameters;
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

pub const SEED_SPIRIT_RULE: &str = "combo.seed-spirit";
pub const MOB_CLUSTER_RULE: &str = "combo.mob-cluster";
pub const VALUE_RULE: &str = "score.best-value";
pub const CYCLE_RULE: &str = "cycle.low-utility";
pub const COMBO_CLUSTER_RADIUS: f64 = 2.5;
pub const COMBO_CLUSTER_MIN_MOBS: usize = 3;

/// Tempo value of removing one enemy from the field, on top of the damage itself.
pub const KILL_TEMPO_BONUS: f64 = 8.0;

/// Board value a placement card is worth. One card is one cast now, so it is a flat term.
pub const PLACEMENT_VALUE_PER_CAST: f64 = 6.0;

/// How much full defensive pressure inflates the value of putting a body down.
pub const DEFENSE_URGENCY_WEIGHT: f64 = 1.5;

/// Scales the tag-based counter score into the same range as the damage-based scores.
pub const COUNTER_WEIGHT: f64 = 3.0;

type MagicRef = Arc<dyn BotMagic>;

/// Decides what the bot casts and where.
///
/// Every affordable card in hand becomes a candidate. Offensive cards are scored by the damage
/// the blast would actually convert at its best landing spot; placement cards are scored by how
/// much the bot needs a body on the field right now. Both are divided by the card's real mana
/// cost, so the choice is value per mana rather than "the biggest thing in hand".
///
/// Runs on the bot executor thread, so the brain is `Send + Sync`. Java draws from
/// `ThreadLocalRandom`; here the brain owns an injected generator behind a lock (`new` seeds it
/// from entropy, `with_random` takes one), and `think_seeded` takes an explicit generator for
/// tests, like Java's package-private `think(..., Random)`.
pub struct BotBrain {
    magic_catalog: Arc<dyn BotMagicCatalog>,
    counter_evaluator: Arc<dyn BotCounterScorer>,
    persona: BotPersona,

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

    pub fn with_random(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        persona: BotPersona,
        opponent_novice_progress: f64,
        random: Box<dyn RandomGenerator + Send>,
    ) -> Self {
        let hospitality_director = (persona.tier == BotTier::Hospitality)
            .then(|| HospitalityDirector::new(opponent_novice_progress));
        Self {
            magic_catalog,
            counter_evaluator,
            persona,
            hospitality_director,
            random: Mutex::new(random),
        }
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
        let threats = ThreatAssessment::observe(
            &bot_eye.game_object_list,
            enemy_side,
            player_pos,
            bot_eye.enemy_player_hp,
        );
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

        // Tutorial hospitality rules only permit summons. Priority combos are combat tactics, so
        // they run for ordinary tiers and still precede the legacy value scorer.
        if self.hospitality_director.is_none() {
            let mut combo = self.find_seed_spirit_combo(
                &hand,
                mana,
                &spell_stats,
                &bot_eye.game_object_list,
                player_pos,
                bot_side,
                random,
            );
            if combo.is_none() {
                combo = self.find_mob_cluster_combo(
                    &hand,
                    mana,
                    &spell_stats,
                    &bot_eye.game_object_list,
                    player_pos,
                    enemy_side,
                    random,
                );
            }
            if let Some(chosen) = combo {
                debug!(
                    "[Bot {:?}] Chose priority rule {}: {}",
                    bot_side, chosen.rule_id, chosen.reason
                );
                return Some(chosen.into_decision());
            }
        }

        let mut plays: Vec<ScoredPlay> = Vec::new();
        let mut has_affordable_card = false;
        let mut cheapest_affordable: Option<&MagicRef> = None;
        let mut cheapest_cost = i32::MAX;

        for magic in &hand {
            if self.hospitality_director.is_some() && !is_summon(magic.as_ref()) {
                continue;
            }

            let cost = spell_stats.mana_cost(magic.as_ref());
            if cost > mana || cost >= UNKNOWN_MANA_COST {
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
                &spell_stats,
                &threats,
                &enemies,
                player_pos,
                bot_side,
                random,
            ) {
                plays.push(play);
            }
        }

        if !plays.is_empty() {
            let chosen = choose_play(plays);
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
            let target = placement_planner::plan(
                player_pos,
                spell_stats.cast_range(cheapest.as_ref()),
                bot_side,
                &threats,
                random,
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

    #[allow(clippy::too_many_arguments)]
    fn build_play(
        &self,
        magic: &MagicRef,
        cost: i32,
        aggression: f64,
        spell_stats: &BotSpellStats,
        threats: &ThreatAssessment,
        enemies: &[BotVisibleObject],
        player_pos: Vector3,
        bot_side: Master,
        random: &mut dyn RandomGenerator,
    ) -> Option<ScoredPlay> {
        let counter_value = self.counter_value(magic.as_ref(), enemies, aggression);
        let cast_range = spell_stats.cast_range(magic.as_ref());

        if !is_summon(magic.as_ref()) {
            let impact = blast_target_selector::best_impact(
                threats.threats(),
                player_pos,
                cast_range,
                spell_stats.blast_radius(magic.as_ref()),
                spell_stats.damage_per_target(magic.as_ref()),
            )?;
            let value = impact.expected_damage
                + KILL_TEMPO_BONUS * impact.lethal_count as f64
                + counter_value;
            return Some(self.scored(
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
                random,
            ));
        }

        let value = PLACEMENT_VALUE_PER_CAST * (1.0 + DEFENSE_URGENCY_WEIGHT * threats.pressure())
            + counter_value;
        let target = placement_planner::plan(player_pos, cast_range, bot_side, threats, random);
        Some(self.scored(
            magic,
            target,
            cost,
            value / cost as f64,
            VALUE_RULE,
            format!(
                "Best placement value for current defensive pressure {}.",
                java_double_to_string(threats.pressure())
            ),
            random,
        ))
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

    #[allow(clippy::too_many_arguments)]
    fn scored(
        &self,
        magic: &MagicRef,
        target: Vector3,
        cost: i32,
        score: f64,
        rule_id: &str,
        reason: String,
        random: &mut dyn RandomGenerator,
    ) -> ScoredPlay {
        let amplitude = noise_amplitude(self.persona.tier);
        let noisy_score = score * (1.0 + (random.next_double() * 2.0 - 1.0) * amplitude);
        ScoredPlay {
            magic_id: magic.id(),
            target,
            cost,
            score,
            noisy_score,
            rule_id: rule_id.to_string(),
            reason,
        }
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

    #[allow(clippy::too_many_arguments)]
    fn find_seed_spirit_combo(
        &self,
        hand: &[MagicRef],
        mana: i32,
        spell_stats: &BotSpellStats,
        objects: &[BotVisibleObject],
        player_pos: Vector3,
        bot_side: Master,
        random: &mut dyn RandomGenerator,
    ) -> Option<ScoredPlay> {
        let seed_spirits: Vec<&BotVisibleObject> = objects
            .iter()
            .filter(|object| object.master == bot_side)
            .filter(|object| object.targetable)
            .filter(|object| object.r#type == PrefabType::SeedSpirit)
            .collect();
        if seed_spirits.is_empty() {
            return None;
        }

        let mut candidates: Vec<ScoredPlay> = Vec::new();
        for magic in hand {
            if !matches!(
                magic.kind(),
                BotMagicKind::VineToss | BotMagicKind::Overgrowth
            ) {
                continue;
            }
            let cost = spell_stats.mana_cost(magic.as_ref());
            if cost > mana {
                continue;
            }
            let cast_range = spell_stats.cast_range(magic.as_ref());
            for seed_spirit in &seed_spirits {
                if seed_spirit.position.distance(player_pos) > cast_range {
                    continue;
                }
                let magic_name = magic.class_name();
                candidates.push(self.scored(
                    magic,
                    seed_spirit.position,
                    cost,
                    1.0 / cost as f64,
                    SEED_SPIRIT_RULE,
                    format!(
                        "{} targets allied SeedSpirit {}.",
                        magic_name, seed_spirit.id
                    ),
                    random,
                ));
            }
        }
        best_noisy(candidates)
    }

    #[allow(clippy::too_many_arguments)]
    fn find_mob_cluster_combo(
        &self,
        hand: &[MagicRef],
        mana: i32,
        spell_stats: &BotSpellStats,
        objects: &[BotVisibleObject],
        player_pos: Vector3,
        enemy_side: Master,
        random: &mut dyn RandomGenerator,
    ) -> Option<ScoredPlay> {
        let enemy_mobs: Vec<BotVisibleObject> = objects
            .iter()
            .filter(|object| object.master == enemy_side && object.mob && object.targetable)
            .copied()
            .collect();
        if enemy_mobs.len() < COMBO_CLUSTER_MIN_MOBS {
            return None;
        }

        let mut candidates: Vec<ScoredPlay> = Vec::new();
        for magic in hand {
            if !magic.is_explosion() {
                continue;
            }
            let cost = spell_stats.mana_cost(magic.as_ref());
            if cost > mana {
                continue;
            }
            if let Some(cluster) = find_best_mob_cluster(
                &enemy_mobs,
                player_pos,
                spell_stats.cast_range(magic.as_ref()),
            ) {
                candidates.push(self.scored(
                    magic,
                    cluster.center,
                    cost,
                    cluster.count as f64 / cost as f64,
                    MOB_CLUSTER_RULE,
                    format!(
                        "{} targets a cluster of {} enemy mobs.",
                        magic.class_name(),
                        cluster.count
                    ),
                    random,
                ));
            }
        }
        best_noisy(candidates)
    }
}

/// A magic that leaves a body on the field builds the bot's own board; everything else lands on a
/// target. The summoning declaration is the same one the board pricing reads, so the two never
/// disagree about what a summon is.
fn is_summon(magic: &dyn BotMagic) -> bool {
    magic.summoning().is_some()
}

pub fn noise_amplitude(tier: BotTier) -> f64 {
    match tier {
        BotTier::Hospitality | BotTier::Elite => 0.0,
        BotTier::Intro => 0.50,
        BotTier::Beginner => 0.30,
        BotTier::Intermediate => 0.18,
        BotTier::Advanced => 0.08,
    }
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
    best_noisy(plays).expect("choose_play is only called with a candidate")
}

// Stream.max keeps the earlier of two equal elements (BinaryOperator.maxBy), unlike
// Iterator::max_by, which keeps the later.
fn best_noisy(plays: Vec<ScoredPlay>) -> Option<ScoredPlay> {
    let mut best: Option<ScoredPlay> = None;
    for play in plays {
        best = match best {
            Some(current) if current.noisy_score.total_cmp(&play.noisy_score) != Ordering::Less => {
                Some(current)
            }
            _ => Some(play),
        };
    }
    best
}

fn find_best_mob_cluster(
    mobs: &[BotVisibleObject],
    player_pos: Vector3,
    cast_range: f64,
) -> Option<MobCluster> {
    let mut best: Option<MobCluster> = None;
    for anchor in mobs {
        let within = |center: Vector3| -> Vec<&BotVisibleObject> {
            mobs.iter()
                .filter(|mob| mob.position.distance(center) <= COMBO_CLUSTER_RADIUS)
                .collect()
        };
        let cluster = within(anchor.position);
        if cluster.len() < COMBO_CLUSTER_MIN_MOBS {
            continue;
        }
        let initial_center = average_position(&cluster);
        let cluster = within(initial_center);
        if cluster.len() < COMBO_CLUSTER_MIN_MOBS {
            continue;
        }
        let center = average_position(&cluster);
        if center.distance(player_pos) > cast_range {
            continue;
        }
        let candidate = MobCluster {
            center,
            count: cluster.len(),
        };
        let better = match &best {
            None => true,
            Some(current) => {
                candidate.count > current.count
                    || (candidate.count == current.count
                        && candidate.center.distance(player_pos)
                            < current.center.distance(player_pos))
            }
        };
        if better {
            best = Some(candidate);
        }
    }
    best
}

fn average_position(objects: &[&BotVisibleObject]) -> Vector3 {
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut z = 0.0_f32;
    for object in objects {
        x += object.position.get_x();
        y += object.position.get_y();
        z += object.position.get_z();
    }
    let count = objects.len() as f32;
    Vector3::new(x / count, y / count, z / count)
}

struct MobCluster {
    center: Vector3,
    count: usize,
}

struct ScoredPlay {
    magic_id: i64,
    target: Vector3,
    cost: i32,
    score: f64,
    noisy_score: f64,
    rule_id: String,
    reason: String,
}

impl ScoredPlay {
    fn into_decision(self) -> InputDecision {
        InputDecision {
            magic_id: self.magic_id,
            target: self.target,
            rule_id: self.rule_id,
            reason: self.reason,
        }
    }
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
    use crate::game::domain::bot::bot_persona::{BotBrainType, BotTemperament};
    use crate::game::domain::bot::bot_spell_stats::test_support::TestMagic;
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

        assert_eq!(decision.rule_id, SEED_SPIRIT_RULE);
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

        assert_eq!(decision.rule_id, MOB_CLUSTER_RULE);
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
