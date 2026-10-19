//! Port of `J/game/domain/bot/ThinkContext.java`.

use std::cell::{RefCell, RefMut};

use crate::game::domain::bot::bot_magic::MagicRef;
use crate::game::domain::bot::bot_skill::BotSkill;
use crate::game::domain::bot::bot_spell_stats::BotSpellStats;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::scored_play::ScoredPlay;
use crate::game::domain::bot::threat_assessment::ThreatAssessment;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::util::random::RandomGenerator;

/// Everything one think pass knows, handed to each
/// [`PriorityRule`](crate::game::domain::bot::priority_rule::PriorityRule) so a new rule needs no
/// new plumbing through the brain.
///
/// - `hand`: the magics in hand, already resolved
/// - `mana`: mana available right now
/// - `objects`: every object the bot saw this frame
/// - `player_pos`: where the bot's own player stands, which is where every cast starts from
/// - `threats`: hostile objects, as the bot's skill assesses them
///
/// Java's record holds the `Random` itself; here the generator is lent for the pass behind a
/// `RefCell`, because rules and the brain draw from it through a shared `&ThinkContext`.
pub struct ThinkContext<'a> {
    pub hand: &'a [MagicRef],
    pub mana: i32,
    pub spell_stats: &'a BotSpellStats,
    pub objects: &'a [BotVisibleObject],
    pub player_pos: Vector3,
    pub bot_side: Master,
    pub enemy_side: Master,
    pub threats: &'a ThreatAssessment,
    pub skill: &'a BotSkill,
    random: RefCell<&'a mut dyn RandomGenerator>,
}

impl<'a> ThinkContext<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        hand: &'a [MagicRef],
        mana: i32,
        spell_stats: &'a BotSpellStats,
        objects: &'a [BotVisibleObject],
        player_pos: Vector3,
        bot_side: Master,
        enemy_side: Master,
        threats: &'a ThreatAssessment,
        skill: &'a BotSkill,
        random: &'a mut dyn RandomGenerator,
    ) -> Self {
        Self {
            hand,
            mana,
            spell_stats,
            objects,
            player_pos,
            bot_side,
            enemy_side,
            threats,
            skill,
            random: RefCell::new(random),
        }
    }

    /// The pass's generator. Hold the guard within one call; never across another draw.
    pub fn random(&self) -> RefMut<'_, &'a mut dyn RandomGenerator> {
        self.random.borrow_mut()
    }

    /// Wraps a candidate with exactly one tier-scaled random perturbation of its score. Every
    /// candidate goes through here once, so the noise a tier adds never compounds.
    pub fn scored(
        &self,
        magic: &MagicRef,
        target: Vector3,
        cost: i32,
        score: f64,
        rule_id: &str,
        reason: String,
    ) -> ScoredPlay {
        let amplitude = self.skill.noise_amplitude();
        let noisy_score = score * (1.0 + (self.random().next_double() * 2.0 - 1.0) * amplitude);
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
}
