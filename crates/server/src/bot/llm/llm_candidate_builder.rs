//! Port of `J/bot/llm/LlmCandidateBuilder.java`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use ac_sim::game::domain::bot::blast_target_selector;
use ac_sim::game::domain::bot::bot_brain::InputDecision;
use ac_sim::game::domain::bot::bot_eye::BotEye;
use ac_sim::game::domain::bot::bot_magic::{BotMagic, BotMagicCatalog};
use ac_sim::game::domain::bot::bot_side_util;
use ac_sim::game::domain::bot::bot_spell_stats::BotSpellStats;
use ac_sim::game::domain::bot::bot_visible_object::BotVisibleObject;
use ac_sim::game::domain::bot::placement_planner;
use ac_sim::game::domain::bot::threat_assessment::ThreatAssessment;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::domain::player_data::MAX_CARD_NUM;
use ac_sim::game::dto::Master;
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterScorer;
use ac_sim::game::util::java_math::{max_f64, signum_f32};
use ac_sim::game::util::random::{JavaRandom, RandomGenerator};

use super::llm_answer::collapse_whitespace;
use super::llm_candidates::{Aim, LlmCandidates, Play};
use super::llm_json::{LlmJson, LlmJsonMap};
use super::magic_descriptions::MagicDescriptions;
use super::unit_guide::{UnitGuide, number, round1, round2};

/// Upper bound on plays, so the prompt stays small and the choice stays easy.
pub const MAX_PLAYS: usize = 16;
/// Enemy units listed in the state.
pub const MAX_STATE_ENEMIES: usize = 12;
/// Own units listed in the state.
pub const MAX_STATE_ALLIES: usize = 8;
/// Pressure at or above which waiting is not offered.
pub const URGENT_PRESSURE: f64 = 0.3;
/// An enemy unit at most this far from the bot's base makes the turn urgent.
pub const URGENT_DISTANCE: f64 = 6.0;
/// Two plays of the same magic whose targets are this close are the same play.
pub const SAME_TARGET_DISTANCE: f64 = 1.0;
/// Net counter score at or above which a magic is strong against the field, and its negative
/// weak.
pub const COUNTER_THRESHOLD: f64 = 1.0;
/// Mana cost `BotSpellStats` reports for a magic with no price; such a magic is never offered.
pub const UNPRICED_COST: i32 = 9_999;
pub const STANDARD_TACTIC: &str = "STANDARD TACTIC";
/// Longest rule-brain reason copied into the standard play's description.
const MAX_STANDARD_REASON: usize = 90;

/// Lanes a summon may be put in, as z coordinates across the 10-wide field: one side, the
/// middle, the other side.
const LANES: [f32; 3] = [2.0, 5.0, 8.0];
/// How far in front of our base a summon put "near our base" stands.
const NEAR_OFFSET: f32 = 3.0;

/// Hands out a fresh generator for one placement, as Java's `Supplier<Random>` does
/// (`ThreadLocalRandom::current` in production, `() -> new Random(7)` in tests).
pub type RandomSupplier = Arc<dyn Fn() -> Box<dyn RandomGenerator> + Send + Sync>;

/// `ThreadLocalRandom::current`: an entropy-seeded generator per call.
pub fn entropy_random() -> RandomSupplier {
    Arc::new(|| Box::new(JavaRandom::from_entropy()))
}

type MagicRef = Arc<dyn BotMagic>;

/// Turns one bot snapshot into the complete plays and the state an LLM request carries.
///
/// A play is one affordable magic and the point it lands on, priced and aimed with the same
/// helpers the rule brain uses: `ThreatAssessment` for what is coming, `BotSpellStats` for cost,
/// range and damage, `BlastTargetSelector` for where a damage spell converts the most damage,
/// and `PlacementPlanner` for where a summon blocks the contested lane. A damage spell also gets
/// one play on the most advanced enemy unit and one on the enemy base when those are not already
/// under its best blast. The rule brain's own pick, when given, comes first and is marked as the
/// standard tactic.
///
/// Each description says in words what the play does to the board, how it matches up against
/// the enemy units on the field, and how far from the bot's base it lands, because the provider
/// reads only the descriptions and the state. Runs on the bot executor and reads only the
/// snapshot and the cached parameters.
pub struct LlmCandidateBuilder {
    magic_catalog: Arc<dyn BotMagicCatalog>,
    counter_evaluator: Option<Arc<dyn BotCounterScorer>>,
    random: RandomSupplier,
    card_menu: bool,
    descriptions: Arc<MagicDescriptions>,
}

impl LlmCandidateBuilder {
    /// `counter_evaluator` may be `None`, in which case every magic is described as neutral.
    pub fn new(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Option<Arc<dyn BotCounterScorer>>,
    ) -> Self {
        Self::with_random(magic_catalog, counter_evaluator, entropy_random())
    }

    pub fn with_random(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Option<Arc<dyn BotCounterScorer>>,
        random: RandomSupplier,
    ) -> Self {
        Self::with_options(
            magic_catalog,
            counter_evaluator,
            random,
            false,
            MagicDescriptions::bundled(),
        )
    }

    pub fn with_options(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Option<Arc<dyn BotCounterScorer>>,
        random: RandomSupplier,
        card_menu: bool,
        descriptions: Arc<MagicDescriptions>,
    ) -> Self {
        Self {
            magic_catalog,
            counter_evaluator,
            random,
            card_menu,
            descriptions,
        }
    }

    /// A builder whose menu is [one option per affordable card](Self::build_cards), for the CARD
    /// mode, where the model decides what to play and code only decides where.
    pub fn cards(
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Option<Arc<dyn BotCounterScorer>>,
        random: RandomSupplier,
    ) -> Self {
        Self::with_options(
            magic_catalog,
            counter_evaluator,
            random,
            true,
            MagicDescriptions::bundled(),
        )
    }

    /// `standard` is the rule brain's decision for the same snapshot, or `None`; offered first
    /// and marked as the standard tactic.
    pub fn build(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        standard: Option<&InputDecision>,
    ) -> LlmCandidates {
        if self.card_menu {
            return self.build_cards(bot_eye, parameters, bot_side);
        }
        let turn = Turn::new(self, bot_eye, parameters, bot_side);

        let mut drafts: Vec<Draft> = Vec::new();
        if let Some(standard) = standard {
            // The rule brain never picks what it cannot pay for; an older or foreign decision
            // might.
            let magic = turn
                .affordable
                .iter()
                .find(|candidate| candidate.id() == standard.magic_id);
            if let Some(magic) = magic {
                let plain = turn.draft(magic, standard.target);
                drafts.push(Draft {
                    magic: magic.clone(),
                    target: standard.target,
                    description: format!(
                        "{STANDARD_TACTIC} (what the rule bot would do: {}): {}",
                        shorten(&standard.reason),
                        plain.description
                    ),
                    impact: plain.impact,
                });
            }
        }
        let mut alternatives: Vec<Draft> = Vec::new();
        for magic in &turn.affordable {
            if magic.summoning().is_some() {
                let target = placement_planner::plan(
                    turn.own_base,
                    turn.stats.cast_range(magic.as_ref()),
                    bot_side,
                    &turn.threats,
                    &mut *(self.random)(),
                );
                drafts.push(turn.draft(magic, target));
                continue;
            }
            let Some(best) = blast_target_selector::best_impact(
                turn.threats.threats(),
                turn.own_base,
                turn.stats.cast_range(magic.as_ref()),
                turn.stats.blast_radius(magic.as_ref()),
                turn.stats.damage_per_target(magic.as_ref()),
            ) else {
                continue;
            };
            let center = best.center;
            drafts.push(turn.draft(magic, center));
            for extra in turn.extra_targets(magic.as_ref(), center) {
                alternatives.push(turn.draft(magic, extra));
            }
        }
        drafts.extend(alternatives);

        let mut plays: Vec<(String, Play)> = Vec::new();
        let mut kept: Vec<&Draft> = Vec::new();
        for draft in &drafts {
            if plays.len() >= MAX_PLAYS {
                break;
            }
            if kept.iter().any(|other| other.same_as(draft)) {
                continue;
            }
            kept.push(draft);
            plays.push((
                format!("p{}", plays.len()),
                Play {
                    magic_id: draft.magic.id(),
                    magic_name: draft.magic.name().to_string(),
                    mana_cost: turn.stats.mana_cost(draft.magic.as_ref()),
                    target: draft.target,
                    description: draft.description.clone(),
                    summon: draft.magic.summoning().is_some(),
                    base_damage: draft.impact.base_damage,
                    unit_damage: draft.impact.unit_damage,
                    aims: Vec::new(),
                },
            ));
        }
        LlmCandidates::new(plays, turn.wait_description(), turn.state())
    }

    /// One option per affordable card, keyed by the magic's name, plus waiting. Each option says
    /// what the card does in the words the player reads (the magic book text), what the unit it
    /// leaves does, and what the card would do on this board right now. No option is marked as
    /// preferred: deciding what to play is the model's job. The point is picked by code, the same
    /// way the rule brain picks it, and picked again from the current snapshot when the answer is
    /// cast. A damage spell whose best target hits no unit and not the base is left out, since
    /// casting it would hit nothing.
    pub fn build_cards(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
    ) -> LlmCandidates {
        let turn = Turn::new(self, bot_eye, parameters, bot_side);
        let mut plays: Vec<(String, Play)> = Vec::new();
        for magic in &turn.affordable {
            if plays.len() >= MAX_PLAYS {
                break;
            }
            let cost = turn.stats.mana_cost(magic.as_ref());
            let mut text = String::from(magic.name());
            let target;
            let mut impact = Impact::none();
            let aims;
            let summon = magic.summoning().is_some();
            if let Some(summoning) = magic.summoning() {
                target = placement_planner::plan(
                    turn.own_base,
                    turn.stats.cast_range(magic.as_ref()),
                    bot_side,
                    &turn.threats,
                    &mut *(self.random)(),
                );
                let unit = summoning.prefab;
                text.push_str(&format!(
                    " (summon, {cost} mana): {} Puts {} {}. It {}. Right now: {}.",
                    self.card_text(magic.as_ref()),
                    summoning.quantity,
                    unit.name(),
                    turn.guide.role(unit),
                    turn.summon_now(unit, target)
                ));
                aims = turn.summon_aims(magic.as_ref(), unit, target);
            } else {
                let radius = turn.stats.blast_radius(magic.as_ref());
                let damage = turn.stats.damage_per_target(magic.as_ref());
                let Some(best) = blast_target_selector::best_impact(
                    turn.threats.threats(),
                    turn.own_base,
                    turn.stats.cast_range(magic.as_ref()),
                    radius,
                    damage,
                ) else {
                    continue;
                };
                target = best.center;
                impact = turn.impact(target, radius, damage);
                if impact.hit.is_empty() && !impact.base_hit {
                    continue;
                }
                text.push_str(&format!(
                    " (spell, {cost} mana, range {}, radius {}, {} damage to each target in the radius): {} Right now its best target ",
                    number(turn.stats.cast_range(magic.as_ref())),
                    number(radius),
                    number(damage),
                    self.card_text(magic.as_ref())
                ));
                turn.append_impact(&mut text, &impact, cost);
                text.push('.');
                // Spells stay aimed by code: asked where to cast, jev hit units instead of the
                // enemy base and won 5 of 24 against 28 of 48 with the code's aim.
                aims = Vec::new();
            }
            let play = Play {
                magic_id: magic.id(),
                magic_name: magic.name().to_string(),
                mana_cost: cost,
                target,
                description: text,
                summon,
                base_damage: impact.base_damage,
                unit_damage: impact.unit_damage,
                aims,
            };
            // LinkedHashMap.put: a repeated name replaces the value where it stands.
            match plays.iter_mut().find(|(key, _)| key == magic.name()) {
                Some(entry) => entry.1 = play,
                None => plays.push((magic.name().to_string(), play)),
            }
        }
        let wait = if plays.is_empty() {
            None
        } else {
            Some(turn.keep_mana_description())
        };
        LlmCandidates::new(plays, wait, turn.state())
    }

    fn card_text(&self, magic: &dyn BotMagic) -> String {
        match self.descriptions.describe(magic.name()) {
            None => String::new(),
            Some(text) if text.ends_with('.') => text.to_string(),
            Some(text) => format!("{text}."),
        }
    }
}

/// What a damage spell lands where it is aimed; all zero for a summon.
#[derive(Debug, Clone, PartialEq)]
struct Impact {
    hit: Vec<String>,
    unit_damage: f64,
    base_damage: f64,
    kills: i32,
    base_hit: bool,
}

impl Impact {
    fn none() -> Self {
        Self {
            hit: Vec::new(),
            unit_damage: 0.0,
            base_damage: 0.0,
            kills: 0,
            base_hit: false,
        }
    }
}

struct Draft {
    magic: MagicRef,
    target: Vector3,
    description: String,
    impact: Impact,
}

impl Draft {
    fn same_as(&self, other: &Draft) -> bool {
        self.magic.id() == other.magic.id()
            && self.target.distance(other.target) <= SAME_TARGET_DISTANCE
    }
}

/// Everything one build reads off the snapshot, computed once.
struct Turn<'a> {
    builder: &'a LlmCandidateBuilder,
    bot_side: Master,
    own_base: Vector3,
    enemy_base: Vector3,
    eye: &'a BotEye,
    stats: BotSpellStats,
    guide: UnitGuide,
    threats: ThreatAssessment,
    enemy_units: Vec<BotVisibleObject>,
    own_units: Vec<BotVisibleObject>,
    hand: Vec<MagicRef>,
    affordable: Vec<MagicRef>,
    counter_text: RefCell<HashMap<i64, String>>,
    objects: HashMap<i32, BotVisibleObject>,
}

impl<'a> Turn<'a> {
    fn new(
        builder: &'a LlmCandidateBuilder,
        eye: &'a BotEye,
        parameters: &Parameters,
        bot_side: Master,
    ) -> Self {
        let enemy_side = bot_side_util::get_enemy_side(bot_side);
        let own_base = bot_side_util::get_player_position(bot_side);
        let enemy_base = bot_side_util::get_player_position(enemy_side);
        let stats = BotSpellStats::new(parameters.clone());
        let threats = ThreatAssessment::observe(
            &eye.game_object_list,
            enemy_side,
            own_base,
            eye.enemy_player_hp,
        );
        let mut objects = HashMap::new();
        for object in &eye.game_object_list {
            objects.entry(object.id).or_insert(*object);
        }
        let mut hand: Vec<MagicRef> = Vec::new();
        let mut affordable: Vec<MagicRef> = Vec::new();
        let mut seen = HashSet::new();
        for &magic_id in &eye.card_list {
            if !seen.insert(magic_id) {
                continue;
            }
            let Some(magic) = builder.magic_catalog.get_magic(magic_id) else {
                continue;
            };
            let cost = stats.mana_cost(magic.as_ref());
            hand.push(magic.clone());
            if cost <= eye.mana && cost < UNPRICED_COST {
                affordable.push(magic);
            }
        }
        Self {
            builder,
            bot_side,
            own_base,
            enemy_base,
            eye,
            guide: UnitGuide::new(parameters.clone()),
            stats,
            threats,
            enemy_units: units(eye, enemy_side, own_base),
            own_units: units(eye, bot_side, enemy_base),
            hand,
            affordable,
            counter_text: RefCell::new(HashMap::new()),
            objects,
        }
    }

    fn draft(&self, magic: &MagicRef, target: Vector3) -> Draft {
        let impact = if magic.summoning().is_some() {
            Impact::none()
        } else {
            self.impact(
                target,
                self.stats.blast_radius(magic.as_ref()),
                self.stats.damage_per_target(magic.as_ref()),
            )
        };
        Draft {
            magic: magic.clone(),
            target,
            description: self.describe(magic.as_ref(), target, &impact),
            impact,
        }
    }

    fn describe(&self, magic: &dyn BotMagic, target: Vector3, impact: &Impact) -> String {
        let cost = self.stats.mana_cost(magic);
        let at = format!(
            " at {}, {} from our base",
            coordinates(target),
            number(target.distance(self.own_base))
        );
        let mut text = String::from(magic.name());
        if let Some(summoning) = magic.summoning() {
            text.push_str(&format!(
                " (summon, cost {cost}){at}: puts {} {}",
                summoning.quantity,
                summoning.prefab.name()
            ));
            if summoning.airborne {
                text.push_str(" (flying)");
            }
            if self.guide.stats(summoning.prefab).known() {
                text.push_str(&format!(" [{}]", self.guide.describe(summoning.prefab)));
            }
            text.push_str(&format!(" in lane z={}; ", number(target.get_z() as f64)));
            match self.enemy_units.first() {
                None => text.push_str("no enemy unit is on the field, so it starts an advance"),
                Some(nearest) => text.push_str(&format!(
                    "blocks the nearest enemy {} ({} from our base)",
                    type_name(nearest),
                    number(nearest.position.distance(self.own_base))
                )),
            }
            text.push_str(&format!(
                "; pressure on our base is {}. ",
                self.pressure_label()
            ));
        } else {
            let radius = self.stats.blast_radius(magic);
            let damage = self.stats.damage_per_target(magic);
            text.push_str(&format!(
                " (damage spell, cost {cost}, {} damage in radius {}){at}: ",
                number(damage),
                number(radius)
            ));
            self.append_impact(&mut text, impact, cost);
            text.push_str(". ");
        }
        text.push_str(&self.counter(magic));
        text
    }

    fn impact(&self, target: Vector3, radius: f64, damage: f64) -> Impact {
        let mut impact = Impact::none();
        for threat in self.threats.threats() {
            if threat.position.distance(target) > radius {
                continue;
            }
            if threat.player_core {
                impact.base_hit = true;
                impact.base_damage += java_min(damage, threat.hp as f64);
                continue;
            }
            // Projectiles in flight count as threats for the rule brain but are not units to the
            // reader; they leave the field on their own.
            let Some(object) = self
                .objects
                .get(&threat.object_id)
                .filter(|object| object.mob)
            else {
                continue;
            };
            impact.hit.push(self.threat_name(object));
            impact.unit_damage += java_min(damage, threat.hp as f64);
            if damage >= threat.hp as f64 {
                impact.kills += 1;
            }
        }
        impact
    }

    fn append_impact(&self, text: &mut String, impact: &Impact, cost: i32) {
        let hit = &impact.hit;
        if hit.is_empty() && !impact.base_hit {
            text.push_str("hits no enemy unit");
            return;
        }
        if !hit.is_empty() {
            text.push_str(&format!(
                "hits {} enemy unit{} ({})",
                hit.len(),
                if hit.len() == 1 { "" } else { "s" },
                hit.join(", ")
            ));
        }
        if impact.base_hit {
            text.push_str(if hit.is_empty() {
                "hits the enemy base"
            } else {
                " and the enemy base"
            });
        }
        let total = impact.unit_damage + impact.base_damage;
        text.push_str(&format!(
            " for {} total damage ({} per mana), kills {}",
            number(total),
            number(if cost > 0 { total / cost as f64 } else { total }),
            impact.kills
        ));
    }

    fn copies_in_hand(&self, magic: &dyn BotMagic) -> i64 {
        self.eye
            .card_list
            .iter()
            .filter(|&&id| id == magic.id())
            .count() as i64
    }

    /// Where a summon or building may stand: blocking the incoming enemies, near our base or as
    /// far forward as it reaches in each of three lanes, or next to our most advanced unit. Each
    /// says which enemies are near that spot, and for a unit that never moves, how many it
    /// reaches.
    fn summon_aims(
        &self,
        magic: &dyn BotMagic,
        unit: PrefabType,
        block: Vector3,
    ) -> Vec<(String, Aim)> {
        let range = self.stats.cast_range(magic);
        let mut aims: Vec<(String, Aim)> = vec![(
            "block".to_string(),
            Aim {
                description: format!(
                    "Between our base and the incoming enemies: {}",
                    self.summon_now(unit, block)
                ),
                target: block,
            },
        )];
        let forward = signum_f32(self.enemy_base.get_x() - self.own_base.get_x());
        for lane in LANES {
            let lane_name = lane_name(lane);
            let near = self.within_range(
                Vector3::new(
                    self.own_base.get_x() + forward * NEAR_OFFSET,
                    self.own_base.get_y(),
                    lane,
                ),
                range,
            );
            self.add_spot(
                &mut aims,
                format!("near_{lane_name}"),
                format!(
                    "Near our base in the {lane_name} lane (z={}): ",
                    number(lane as f64)
                ),
                unit,
                near,
            );
            let lane_offset = (lane - self.own_base.get_z()) as f64;
            let depth = max_f64(0.0, range * range - lane_offset * lane_offset).sqrt() * 0.95;
            let far = Vector3::new(
                self.own_base.get_x() + forward * depth as f32,
                self.own_base.get_y(),
                lane,
            );
            self.add_spot(
                &mut aims,
                format!("forward_{lane_name}"),
                format!(
                    "As far toward the enemy base as it reaches in the {lane_name} lane (z={}): ",
                    number(lane as f64)
                ),
                unit,
                far,
            );
        }
        if let Some(ally) = self
            .own_units
            .iter()
            .find(|ally| ally.position.distance(self.own_base) <= range)
        {
            self.add_spot(
                &mut aims,
                "ally".to_string(),
                format!("Next to our {} ({} hp): ", type_name(ally), ally.hp),
                unit,
                ally.position,
            );
        }
        aims
    }

    fn add_spot(
        &self,
        aims: &mut Vec<(String, Aim)>,
        key: String,
        label: String,
        unit: PrefabType,
        spot: Vector3,
    ) {
        let taken = aims
            .iter()
            .any(|(_, aim)| aim.target.distance(spot) <= SAME_TARGET_DISTANCE);
        if !taken {
            aims.push((
                key,
                Aim {
                    description: format!("{label}{}", self.summon_now(unit, spot)),
                    target: spot,
                },
            ));
        }
    }

    fn within_range(&self, spot: Vector3, range: f64) -> Vector3 {
        let distance = spot.distance(self.own_base);
        if distance <= range || distance == 0.0 {
            return spot;
        }
        self.own_base.plus(
            spot.subtract(self.own_base)
                .normalize()
                .multiply(range as f32),
        )
    }

    /// Where a summon would stand and which enemies are near that spot.
    fn summon_now(&self, unit: PrefabType, spot: Vector3) -> String {
        let mut text = format!(
            "it would be placed {} from our base",
            number(spot.distance(self.own_base))
        );
        let Some(nearest) = self.enemy_units.iter().min_by(|a, b| {
            a.position
                .distance(spot)
                .total_cmp(&b.position.distance(spot))
        }) else {
            text.push_str(", and no enemy unit is on the field");
            return text;
        };
        text.push_str(&format!(
            "; the nearest enemy unit to that spot is a {} {} away",
            type_name(nearest),
            number(nearest.position.distance(spot))
        ));
        let reach = self.guide.reach(unit);
        if self.guide.stats(unit).speed <= 0.0 && reach > 0.0 {
            let in_reach = self
                .enemy_units
                .iter()
                .filter(|enemy| enemy.position.distance(spot) <= reach)
                .count();
            text.push_str(&format!(
                "; {in_reach} enemy unit{} within its reach of {} now",
                if in_reach == 1 { " is" } else { "s are" },
                number(reach)
            ));
        }
        text
    }

    /// Waiting, with the cards it would save for.
    fn keep_mana_description(&self) -> String {
        let later: Vec<String> = self
            .hand
            .iter()
            .filter(|magic| {
                let cost = self.stats.mana_cost(magic.as_ref());
                cost > self.eye.mana && cost < UNPRICED_COST
            })
            .map(|magic| {
                format!(
                    "{} ({} mana)",
                    magic.name(),
                    self.stats.mana_cost(magic.as_ref())
                )
            })
            .collect();
        let full = self.eye.card_list.len() >= MAX_CARD_NUM;
        format!(
            "Cast nothing now and keep the mana; mana is {}{}{}",
            self.eye.mana,
            if later.is_empty() {
                ", and every card in hand is already affordable.".to_string()
            } else {
                format!(
                    ", and these cards in hand are not affordable yet: {}.",
                    later.join(", ")
                )
            },
            if full {
                " The hand is full, so no new card is drawn while nothing is played."
            } else {
                ""
            }
        )
    }

    /// The most advanced enemy unit and the enemy base, when in range and not under the best
    /// blast.
    fn extra_targets(&self, magic: &dyn BotMagic, center: Vector3) -> Vec<Vector3> {
        let range = self.stats.cast_range(magic);
        let radius = self.stats.blast_radius(magic);
        let mut extras = Vec::new();
        if let Some(unit) = self
            .enemy_units
            .iter()
            .find(|unit| unit.position.distance(self.own_base) <= range)
            .filter(|unit| unit.position.distance(center) > radius)
        {
            extras.push(unit.position);
        }
        if let Some(threat) = self.threats.threats().iter().find(|threat| {
            threat.player_core
                && threat.position.distance(self.own_base) <= range
                && threat.position.distance(center) > radius
        }) {
            extras.push(threat.position);
        }
        extras
    }

    fn counter(&self, magic: &dyn BotMagic) -> String {
        if let Some(text) = self.counter_text.borrow().get(&magic.id()) {
            return text.clone();
        }
        let text = if self.enemy_units.is_empty() {
            "No enemy units on the field to counter.".to_string()
        } else {
            match &self.builder.counter_evaluator {
                None => "Neutral against the enemy units on the field.".to_string(),
                Some(counter_evaluator) => {
                    let net = counter_evaluator.evaluate(magic, &self.enemy_units)
                        - counter_evaluator.evaluate_vulnerability(magic, &self.enemy_units);
                    let label = if net >= COUNTER_THRESHOLD {
                        "Strong"
                    } else if net <= -COUNTER_THRESHOLD {
                        "Weak"
                    } else {
                        "Neutral"
                    };
                    format!(
                        "{label} against the enemy units on the field (counter score {}{}).",
                        if net > 0.0 { "+" } else { "" },
                        number(net)
                    )
                }
            }
        };
        self.counter_text
            .borrow_mut()
            .insert(magic.id(), text.clone());
        text
    }

    fn urgent(&self) -> bool {
        self.threats.pressure() >= URGENT_PRESSURE
            || self
                .enemy_units
                .first()
                .is_some_and(|nearest| nearest.position.distance(self.own_base) <= URGENT_DISTANCE)
    }

    /// Offered only when nothing is urgent and the dearest magic in hand is not affordable yet.
    fn wait_description(&self) -> Option<String> {
        if self.urgent() {
            return None;
        }
        let dearest = first_max_by_key(
            self.hand
                .iter()
                .filter(|magic| self.stats.mana_cost(magic.as_ref()) < UNPRICED_COST),
            |magic| self.stats.mana_cost(magic.as_ref()),
        )?;
        let dearest_cost = self.stats.mana_cost(dearest.as_ref());
        if dearest_cost <= self.eye.mana {
            return None;
        }
        let nearest = match self.enemy_units.first() {
            None => "no enemy unit is on the field".to_string(),
            Some(nearest) => format!(
                "the nearest enemy unit is {} from our base",
                number(nearest.position.distance(self.own_base))
            ),
        };
        Some(format!(
            "Cast nothing now and save mana for {} (cost {dearest_cost}), mana is {} now; nothing is urgent: {nearest}.",
            dearest.name(),
            self.eye.mana
        ))
    }

    fn state(&self) -> LlmJsonMap {
        let mut state = LlmJsonMap::new();
        state.put(
            "side",
            if self.bot_side == Master::LeftPlayer {
                "left"
            } else {
                "right"
            },
        );
        state.put("ourHp", self.own_hp());
        state.put("enemyHp", self.eye.enemy_player_hp);
        state.put("mana", self.eye.mana);
        state.put("pressure", round2(self.threats.pressure()));
        state.put("enemyNearOurBase", self.urgent());
        let hand: Vec<LlmJson> = self
            .hand
            .iter()
            .map(|magic| {
                let mut card = LlmJsonMap::new();
                card.put("magic", magic.name());
                card.put("cost", self.stats.mana_cost(magic.as_ref()));
                card.put("copies", self.copies_in_hand(magic.as_ref()));
                LlmJson::from(card)
            })
            .collect();
        state.put("hand", hand);
        state.put(
            "handSlotsUsed",
            format!("{} of {}", self.eye.card_list.len(), MAX_CARD_NUM),
        );
        state.put(
            "enemyUnits",
            summarise(
                &self.enemy_units,
                MAX_STATE_ENEMIES,
                self.own_base,
                "toOurBase",
                &self.guide,
            ),
        );
        state.put(
            "ourUnits",
            summarise(
                &self.own_units,
                MAX_STATE_ALLIES,
                self.enemy_base,
                "toEnemyBase",
                &self.guide,
            ),
        );
        state.put("unitGuide", self.unit_guide());
        state
    }

    /// Every unit type on the field or summonable from hand, with what it does, sorted by name.
    fn unit_guide(&self) -> LlmJsonMap {
        let mut types: BTreeMap<String, String> = BTreeMap::new();
        for unit in self.enemy_units.iter().chain(self.own_units.iter()) {
            types
                .entry(type_name(unit).to_string())
                .or_insert_with(|| self.guide.describe(unit.r#type));
        }
        for magic in &self.hand {
            if let Some(summoning) = magic.summoning() {
                types
                    .entry(summoning.prefab.name().to_string())
                    .or_insert_with(|| self.guide.describe(summoning.prefab));
            }
        }
        let mut guide = LlmJsonMap::new();
        for (name, description) in types {
            guide.put(name, description);
        }
        guide
    }

    /// "WindSpirit (hits our base for 300 in 2.3s)" for an enemy unit that is under a blast.
    fn threat_name(&self, object: &BotVisibleObject) -> String {
        let unit = self.guide.stats(object.r#type);
        let eta = unit.seconds_to_reach(object.position.distance(self.own_base));
        match eta {
            Some(eta) if unit.damage > 0.0 => format!(
                "{} (hits our base for {} in {}s)",
                type_name(object),
                number(unit.damage),
                number(eta)
            ),
            _ => type_name(object).to_string(),
        }
    }

    fn own_hp(&self) -> Option<i32> {
        self.eye
            .game_object_list
            .iter()
            .find(|object| object.master == self.bot_side && object.r#type == PrefabType::Player)
            .map(|object| object.hp)
    }

    fn pressure_label(&self) -> String {
        let pressure = self.threats.pressure();
        let label = if pressure >= 0.7 {
            "high"
        } else if pressure >= URGENT_PRESSURE {
            "medium"
        } else {
            "low"
        };
        format!("{label} ({})", java_double(round2(pressure)))
    }
}

/// Living units of one side, nearest to `from` first; the player bodies are left out.
fn units(bot_eye: &BotEye, side: Master, from: Vector3) -> Vec<BotVisibleObject> {
    let mut units: Vec<BotVisibleObject> = bot_eye
        .game_object_list
        .iter()
        .filter(|object| {
            object.master == side
                && object.targetable
                && object.mob
                && object.r#type != PrefabType::Player
        })
        .copied()
        .collect();
    // A stable sort, as Stream.sorted is.
    units.sort_by(|a, b| {
        a.position
            .distance(from)
            .total_cmp(&b.position.distance(from))
    });
    units
}

fn summarise(
    objects: &[BotVisibleObject],
    limit: usize,
    from: Vector3,
    distance_name: &str,
    guide: &UnitGuide,
) -> Vec<LlmJson> {
    objects
        .iter()
        .take(limit)
        .map(|object| {
            let mut row = LlmJsonMap::new();
            let distance = object.position.distance(from);
            row.put("type", type_name(object));
            row.put("hp", object.hp);
            row.put(distance_name, round1(distance));
            if let Some(eta) = guide.stats(object.r#type).seconds_to_reach(distance) {
                row.put("secondsToHitBase", round1(eta));
            }
            row.put("z", round1(object.position.get_z() as f64));
            LlmJson::from(row)
        })
        .collect()
}

fn type_name(object: &BotVisibleObject) -> &'static str {
    object.r#type.name()
}

fn shorten(reason: &str) -> String {
    if reason.trim().is_empty() {
        return "no reason given".to_string();
    }
    let mut text = collapse_whitespace(reason.trim());
    if text.ends_with('.') {
        text.pop();
    }
    text.chars().take(MAX_STANDARD_REASON).collect()
}

fn coordinates(position: Vector3) -> String {
    format!(
        "({}, {})",
        number(position.get_x() as f64),
        number(position.get_z() as f64)
    )
}

/// `Math.min(double, double)` for the non-NaN values met here.
fn java_min(a: f64, b: f64) -> f64 {
    if a <= b { a } else { b }
}

/// `String.valueOf(double)` for the small values printed here: `0.69`, `1.0`, `0.0`.
fn java_double(value: f64) -> String {
    format!("{value:?}")
}

fn lane_name(lane: f32) -> &'static str {
    if lane < 4.0 {
        "low"
    } else if lane > 6.0 {
        "high"
    } else {
        "middle"
    }
}

/// `Stream.max(Comparator.comparingInt(key))`: the first of the greatest, where Rust's
/// `Iterator::max_by_key` keeps the last.
fn first_max_by_key<T, K: Ord>(items: impl Iterator<Item = T>, key: impl Fn(&T) -> K) -> Option<T> {
    let mut best: Option<(K, T)> = None;
    for item in items {
        let item_key = key(&item);
        if best
            .as_ref()
            .is_none_or(|(best_key, _)| item_key > *best_key)
        {
            best = Some((item_key, item));
        }
    }
    best.map(|(_, item)| item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_candidates::WAIT;
    use crate::bot::llm::test_support::fixtures::{
        self, FIRE_SHOT_ID, ROCK_GOLEM_ID, SLIME_SUMMON_ID,
    };
    use crate::bot::llm::test_support::{
        FakeCatalog, FixedCounters, RecordingCounters, ZeroDefaultParameters,
    };
    use std::sync::Mutex;

    fn play(candidates: &LlmCandidates, magic_id: i64) -> &Play {
        candidates
            .plays()
            .iter()
            .map(|(_, play)| play)
            .find(|play| play.magic_id == magic_id)
            .expect("play of that magic")
    }

    fn keys(candidates: &LlmCandidates) -> Vec<&str> {
        candidates
            .plays()
            .iter()
            .map(|(key, _)| key.as_str())
            .collect()
    }

    fn decision(magic_id: i64, target: Vector3, rule_id: &str, reason: &str) -> InputDecision {
        InputDecision {
            magic_id,
            target,
            rule_id: rule_id.to_string(),
            reason: reason.to_string(),
        }
    }

    #[test]
    fn offers_complete_plays_of_affordable_magics_only() {
        let candidates = fixtures::candidates();

        // The golem costs 8 with 5 mana. fire_shot gets its best blast and the most advanced
        // slime.
        assert_eq!(keys(&candidates), ["p0", "p1"]);
        let best = candidates.play("p0").expect("p0");
        assert_eq!(best.magic_id, FIRE_SHOT_ID);
        assert_eq!(best.mana_cost, 3);
        assert_eq!(best.target, Vector3::new(6.0, 0.0, 6.0));
        assert_eq!(
            best.description,
            "fire_shot (damage spell, cost 3, 20 damage in radius 1.5) at (6, 6), 5.1 from our base: \
             hits 2 enemy units (FireSlime, FireSlime) for 35 total damage (11.7 per mana), kills 1. \
             Neutral against the enemy units on the field (counter score 0)."
        );
        let advanced = candidates.play("p1").expect("p1");
        assert_eq!(advanced.target, Vector3::new(3.5, 0.0, 4.0));
        assert!(
            advanced
                .description
                .contains("at (3.5, 4), 2.7 from our base: hits 1 enemy unit (FireSlime)")
        );
        assert!(advanced.description.contains("kills 1"));
    }

    #[test]
    fn summon_plays_say_what_they_put_down_and_what_they_block() {
        let candidates = fixtures::builder().build(
            &fixtures::eye_with(fixtures::full_hand(), 9),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        let slimes = play(&candidates, SLIME_SUMMON_ID);
        assert!(
            slimes.description.starts_with(
                "wind_slime_summon (summon, cost 4) at (2.6, 5), 1.6 from our base: \
                 puts 2 WindSlime (flying) in lane z=5; blocks the nearest enemy FireSlime (2.7 from our base); \
                 pressure on our base is medium (0.69)."
            ),
            "{}",
            slimes.description
        );
        assert!(
            play(&candidates, ROCK_GOLEM_ID)
                .description
                .contains("puts 1 RockGolem in lane")
        );
    }

    #[test]
    fn says_plainly_how_each_magic_matches_the_enemy_units() {
        let counters = FixedCounters::new()
            .evaluate(FIRE_SHOT_ID, 3.0)
            .vulnerability(SLIME_SUMMON_ID, 1.5);

        let candidates = fixtures::builder_with(Some(Arc::new(counters))).build(
            &fixtures::eye_with(fixtures::full_hand(), 9),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        assert!(
            play(&candidates, FIRE_SHOT_ID)
                .description
                .ends_with("Strong against the enemy units on the field (counter score +3).")
        );
        assert!(
            play(&candidates, SLIME_SUMMON_ID)
                .description
                .ends_with("Weak against the enemy units on the field (counter score -1.5).")
        );
        assert!(
            play(&candidates, ROCK_GOLEM_ID)
                .description
                .ends_with("Neutral against the enemy units on the field (counter score 0).")
        );
    }

    #[test]
    fn counter_is_scored_on_enemy_units_only() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let counters = RecordingCounters { seen: seen.clone() };

        fixtures::builder_with(Some(Arc::new(counters))).build(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        let seen = seen.lock().expect("test lock");
        let first = seen.first().expect("scored at least once");
        assert!(first.iter().all(|object: &BotVisibleObject| object.r#type
            == PrefabType::FireSlime
            && object.master == Master::RightPlayer));
    }

    #[test]
    fn offers_wait_only_when_nothing_is_urgent_and_a_dearer_magic_is_in_hand() {
        let saving = fixtures::builder().build(
            &fixtures::quiet_eye(fixtures::full_hand(), 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );
        assert!(saving.offers_wait());
        assert_eq!(
            saving.criteria().get_str(WAIT),
            Some(
                "Cast nothing now and save mana for rock_golem_summon (cost 8), mana is 5 now; \
                 nothing is urgent: the nearest enemy unit is 13 from our base."
            )
        );
        assert_eq!(saving.criteria().keys().last(), Some(WAIT));

        let rich = fixtures::builder().build(
            &fixtures::quiet_eye(fixtures::full_hand(), 9),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );
        assert!(!rich.offers_wait(), "everything is affordable already");

        let pushed = fixtures::builder().build(
            &fixtures::eye_with(fixtures::full_hand(), 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );
        assert!(!pushed.offers_wait(), "enemies are close to our base");
        assert!(!pushed.criteria().contains_key(WAIT));
    }

    #[test]
    fn the_rule_brains_play_comes_first_marked_as_the_standard_tactic() {
        let rule = decision(
            FIRE_SHOT_ID,
            Vector3::new(5.0, 0.0, 5.0),
            "combo.mob-cluster",
            "AbstractExplosionMagic targets a cluster of 3 enemy mobs.",
        );

        let candidates = fixtures::builder().build(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            Some(&rule),
        );

        assert_eq!(candidates.plays().len(), 3);
        let standard = candidates.play("p0").expect("p0");
        assert_eq!(standard.target, Vector3::new(5.0, 0.0, 5.0));
        assert!(standard.description.starts_with(
            "STANDARD TACTIC (what the rule bot would do: AbstractExplosionMagic targets a cluster \
             of 3 enemy mobs): fire_shot (damage spell, cost 3, 20 damage in radius 1.5) at (5, 5), \
             4 from our base: hits 1 enemy unit (FireSlime)"
        ));
    }

    #[test]
    fn the_rule_brains_play_replaces_the_same_play_instead_of_repeating_it() {
        let rule = decision(
            FIRE_SHOT_ID,
            Vector3::new(6.0, 0.0, 6.5),
            "score.best-value",
            "Best offensive value covers 2 target(s).",
        );

        let candidates = fixtures::builder().build(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            Some(&rule),
        );

        assert_eq!(keys(&candidates), ["p0", "p1"]);
        let standard = candidates.play("p0").expect("p0");
        assert!(standard.description.starts_with("STANDARD TACTIC"));
        assert_eq!(standard.target, Vector3::new(6.0, 0.0, 6.5));
        assert_eq!(
            candidates.play("p1").map(|play| play.target),
            Some(Vector3::new(3.5, 0.0, 4.0))
        );
    }

    #[test]
    fn an_unknown_or_unaffordable_rule_magic_is_left_out() {
        let unknown = decision(999, Vector3::new(5.0, 0.0, 5.0), "x", "y");
        let golem = decision(ROCK_GOLEM_ID, Vector3::new(5.0, 0.0, 5.0), "x", "y");

        for rule in [unknown, golem] {
            let candidates = fixtures::builder().build(
                &fixtures::eye(),
                &fixtures::parameters(),
                Master::LeftPlayer,
                Some(&rule),
            );
            assert!(candidates.criteria().iter().all(|(_, text)| {
                !text
                    .as_str()
                    .unwrap_or_default()
                    .starts_with("STANDARD TACTIC")
            }));
        }
    }

    #[test]
    fn an_enemy_base_in_range_is_aimed_at_and_the_most_advanced_unit_stays_an_option() {
        let eye = BotEye::new(
            vec![
                fixtures::visible(
                    1,
                    Master::LeftPlayer,
                    PrefabType::Player,
                    (1.0, 5.0),
                    60,
                    true,
                ),
                fixtures::visible(
                    2,
                    Master::RightPlayer,
                    PrefabType::Player,
                    (17.0, 5.0),
                    88,
                    true,
                ),
                fixtures::visible(
                    11,
                    Master::LeftPlayer,
                    PrefabType::FireSlime,
                    (12.0, 5.0),
                    25,
                    true,
                ),
            ],
            vec![FIRE_SHOT_ID],
            5,
            60,
        );
        let parameters = fixtures::parameters_builder()
            .with("fire_shot", "range", 17.0)
            .build();

        let candidates = fixtures::builder().build(&eye, &parameters, Master::RightPlayer, None);

        assert_eq!(candidates.plays().len(), 2);
        assert!(
            candidates
                .play("p0")
                .expect("p0")
                .description
                .contains("at (1, 5), 16 from our base: hits the enemy base for 20 total damage")
        );
        assert!(candidates.play("p1").expect("p1").description.contains(
            "at (12, 5), 5 from our base: hits 1 enemy unit (FireSlime) for 20 total damage (6.7 per mana), kills 0"
        ));
        let state = candidates.state();
        assert_eq!(state.get_str("side"), Some("right"));
        assert_eq!(state.get("ourHp"), Some(&LlmJson::Int(88)));
        assert_eq!(state.get("enemyHp"), Some(&LlmJson::Int(60)));
    }

    #[test]
    fn caps_the_plays() {
        let mut catalog = FakeCatalog::new();
        let mut hand = Vec::new();
        for id in 100..120 {
            catalog = catalog.with(fixtures::magic(id, &format!("bolt_{id}")));
            hand.push(id);
        }
        let parameters = ZeroDefaultParameters::new()
            .with_prefix("bolt_", "mana_cost", 1.0)
            .with_prefix("bolt_", "range", 10.0)
            .with_prefix("bolt_", "radius", 1.0)
            .build();
        let eye = fixtures::eye_with(hand, 20);

        let candidates = LlmCandidateBuilder::with_random(
            Arc::new(catalog),
            None,
            Arc::new(|| Box::new(JavaRandom::new(1))),
        )
        .build(&eye, &parameters, Master::LeftPlayer, None);

        assert_eq!(candidates.plays().len(), MAX_PLAYS);
        assert!(candidates.play("p15").is_some());
    }

    #[test]
    fn the_state_is_compact_and_carries_both_hp_and_the_pressure() {
        let candidates = fixtures::candidates();
        let state = candidates.state();

        assert_eq!(
            state.keys().collect::<Vec<_>>(),
            [
                "side",
                "ourHp",
                "enemyHp",
                "mana",
                "pressure",
                "enemyNearOurBase",
                "hand",
                "handSlotsUsed",
                "enemyUnits",
                "ourUnits",
                "unitGuide"
            ]
        );
        assert_eq!(state.get("ourHp"), Some(&LlmJson::Int(90)));
        assert_eq!(state.get("enemyHp"), Some(&LlmJson::Int(88)));
        assert_eq!(state.get("mana"), Some(&LlmJson::Int(5)));
        assert_eq!(state.get("pressure"), Some(&LlmJson::Double(0.69)));
        assert_eq!(state.get("enemyNearOurBase"), Some(&LlmJson::Bool(true)));
        let enemies = state
            .get("enemyUnits")
            .and_then(LlmJson::as_list)
            .expect("enemy units");
        // The projectile and the enemy player body are not units.
        assert_eq!(enemies.len(), 4);
        let first = enemies[0].as_map().expect("row");
        assert_eq!(
            first.iter().collect::<Vec<_>>(),
            [
                ("type", &LlmJson::from("FireSlime")),
                ("hp", &LlmJson::Int(20)),
                ("toOurBase", &LlmJson::Double(2.7)),
                ("z", &LlmJson::Double(4.0)),
            ]
        );
        let ours = state
            .get("ourUnits")
            .and_then(LlmJson::as_list)
            .expect("our units");
        assert_eq!(
            ours[0].as_map().and_then(|row| row.get("toEnemyBase")),
            Some(&LlmJson::Double(13.0))
        );
        assert_eq!(
            serde_json::to_string(&first).ok().as_deref(),
            Some(r#"{"type":"FireSlime","hp":20,"toOurBase":2.7,"z":4.0}"#)
        );
    }

    #[test]
    fn nothing_affordable_means_nothing_to_ask() {
        let candidates = fixtures::builder().build(
            &fixtures::eye_with(fixtures::full_hand(), 2),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        assert!(!candidates.has_plays());
    }

    // LlmCardMenuTest

    fn card_builder() -> LlmCandidateBuilder {
        fixtures::card_builder_with_text(&[("fire_shot", "Fires a test bolt.")])
    }

    #[test]
    fn offers_one_option_per_affordable_card_keyed_by_its_name_and_waiting() {
        let cards = card_builder().build(
            &fixtures::eye_with(vec![FIRE_SHOT_ID, SLIME_SUMMON_ID, ROCK_GOLEM_ID], 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        let criteria = cards.criteria();
        let mut keys: Vec<&str> = criteria.keys().collect();
        keys.sort_unstable();
        assert_eq!(keys, ["fire_shot", "wait", "wind_slime_summon"]);
    }

    #[test]
    fn a_spell_says_what_the_card_does_and_what_it_would_hit_now() {
        let cards = card_builder().build(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );
        let fire_shot = cards.describe(Some("fire_shot")).unwrap_or_default();

        assert!(fire_shot.starts_with(
            "fire_shot (spell, 3 mana, range 10, radius 1.5, 20 damage to each target in the radius): Fires a test bolt."
        ));
        assert!(fire_shot.contains("Right now its best target hits"));
    }

    #[test]
    fn a_unit_that_never_moves_says_so_and_counts_the_enemies_it_would_reach() {
        let slime = crate::bot::llm::unit_guide::object_name(PrefabType::WindSlime);
        let parameters = fixtures::parameters_builder()
            .with(slime, "hp", 100.0)
            .with(slime, "push_force", 3.0)
            .with(slime, "push_range_x", 6.0)
            .build();

        let cards = card_builder().build(
            &fixtures::eye_with(vec![SLIME_SUMMON_ID], 5),
            &parameters,
            Master::LeftPlayer,
            None,
        );
        let summon = cards
            .describe(Some("wind_slime_summon"))
            .unwrap_or_default();

        assert!(summon.contains("stays where it is placed and never moves"));
        assert!(summon.contains("blows enemy units back"));
        assert!(summon.contains("within its reach of 6 now"), "{summon}");
    }

    #[test]
    fn a_spell_with_nothing_to_hit_is_left_out() {
        let cards = card_builder().build(
            &fixtures::quiet_eye(vec![FIRE_SHOT_ID, SLIME_SUMMON_ID], 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        assert_eq!(
            cards.criteria().keys().collect::<Vec<_>>(),
            ["wind_slime_summon", "wait"]
        );
    }

    #[test]
    fn the_state_counts_copies_and_hand_slots_and_waiting_says_a_full_hand_draws_nothing() {
        let full_hand = vec![
            FIRE_SHOT_ID,
            FIRE_SHOT_ID,
            ROCK_GOLEM_ID,
            ROCK_GOLEM_ID,
            ROCK_GOLEM_ID,
            SLIME_SUMMON_ID,
        ];

        let cards = card_builder().build(
            &fixtures::eye_with(full_hand, 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        assert_eq!(cards.state().get_str("handSlotsUsed"), Some("6 of 6"));
        let hand =
            serde_json::to_string(cards.state().get("hand").expect("hand")).unwrap_or_default();
        assert!(hand.contains(r#"{"magic":"fire_shot","cost":3,"copies":2}"#));
        assert!(hand.contains(r#"{"magic":"rock_golem_summon","cost":8,"copies":3}"#));
        let wait = cards.wait_description().unwrap_or_default();
        assert!(wait.contains("rock_golem_summon (8 mana)"));
        assert!(wait.contains("The hand is full, so no new card is drawn"));
    }

    #[test]
    fn no_option_is_marked_as_the_rule_bots_play() {
        let rule = decision(
            FIRE_SHOT_ID,
            Vector3::new(6.0, 0.0, 6.5),
            "rule.test",
            "rule",
        );

        let cards = card_builder().build(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            Some(&rule),
        );

        assert!(
            cards
                .criteria()
                .iter()
                .all(|(_, text)| !text.as_str().unwrap_or_default().contains(STANDARD_TACTIC))
        );
    }

    #[test]
    fn a_spell_is_aimed_by_code_and_asks_no_aim_question() {
        let cards = card_builder().build(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        assert!(cards.play("fire_shot").expect("fire_shot").aims.is_empty());
    }

    #[test]
    fn a_summon_offers_lanes_at_two_depths_and_blocking() {
        let cards = card_builder().build(
            &fixtures::quiet_eye(vec![SLIME_SUMMON_ID], 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );
        let slime = cards.play("wind_slime_summon").expect("slime");

        for key in ["block", "near_low", "near_high"] {
            assert!(slime.aim(key).is_some(), "{key}");
        }
        let near_low = slime.aim("near_low").expect("near_low");
        assert_eq!(near_low.target.get_z(), 2.0);
        assert!(
            near_low
                .description
                .starts_with("Near our base in the low lane (z=2)")
        );
        assert!(
            slime
                .aims
                .iter()
                .all(|(_, aim)| aim.target.distance(Vector3::new(1.0, 0.0, 5.0)) <= 6.01)
        );
    }

    #[test]
    fn the_chosen_aim_names_the_point_the_summon_is_put() {
        use crate::bot::llm::llm_answer::LlmAnswer;
        let cards = card_builder().build(
            &fixtures::quiet_eye(vec![SLIME_SUMMON_ID], 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );
        let slime = cards.play("wind_slime_summon").expect("slime");

        let decision = LlmAnswer::with_aim(
            "wind_slime_summon",
            None,
            Some(0.9),
            Some("near_high".to_string()),
        )
        .to_decision(&cards, "llm.jev")
        .expect("decision");

        assert_eq!(
            Some(decision.target),
            slime.aim("near_high").map(|aim| aim.target)
        );
        assert_eq!(
            LlmAnswer::with_aim(
                "wind_slime_summon",
                None,
                Some(0.9),
                Some("nowhere".to_string())
            )
            .to_decision(&cards, "llm.jev")
            .map(|decision| decision.target),
            Some(slime.target),
            "an unknown aim falls back to the card's own point"
        );
    }

    #[test]
    fn the_bundled_card_text_is_used_by_the_card_builder() {
        let cards = fixtures::card_builder_bundled().build(
            &fixtures::eye_with(vec![SLIME_SUMMON_ID], 5),
            &fixtures::parameters(),
            Master::LeftPlayer,
            None,
        );

        assert!(cards.play("wind_slime_summon").is_some());
    }
}
