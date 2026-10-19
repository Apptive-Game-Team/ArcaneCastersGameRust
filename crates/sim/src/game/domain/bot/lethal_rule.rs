//! Port of `J/game/domain/bot/LethalRule.java`.

use crate::game::domain::bot::bot_capability::BotCapability;
use crate::game::domain::bot::priority_rule::PriorityRule;
use crate::game::domain::bot::scored_play::{self, ScoredPlay};
use crate::game::domain::bot::think_context::ThinkContext;

pub const RULE_ID: &str = "finish.lethal";

/// Ends the match when a single affordable spell can.
///
/// The value scorer already weighs damage on the enemy player up, but only as a factor: a juicy
/// cluster of summons can still outrank the hit that wins. Nothing on the field is worth more than
/// that hit, so it is taken before anything is weighed.
pub struct LethalRule;

impl PriorityRule for LethalRule {
    fn capability(&self) -> BotCapability {
        BotCapability::Lethal
    }

    fn find(&self, context: &ThinkContext<'_>) -> Option<ScoredPlay> {
        let enemy_player = *context
            .threats
            .threats()
            .iter()
            .find(|threat| threat.player_core)?;

        let mut candidates: Vec<ScoredPlay> = Vec::new();
        for magic in context.hand {
            if magic.summoning().is_some() {
                continue;
            }
            let cost = context.spell_stats.mana_cost(magic.as_ref());
            if cost > context.mana {
                continue;
            }
            if enemy_player.position.distance(context.player_pos)
                > context.spell_stats.cast_range(magic.as_ref())
            {
                continue;
            }
            // Only a damage the parameters actually state. The scorer's fallback guess is fine
            // for ranking blasts, but a finisher that does not finish wastes the turn that
            // mattered.
            let damage = context.spell_stats.stated_damage(magic.as_ref());
            if damage <= 0.0 || damage < enemy_player.hp as f64 {
                continue;
            }
            // Cheapest finisher first: the game ends either way, so there is nothing to gain from
            // a bigger one, and the cheaper one leaves mana for anything that goes wrong.
            candidates.push(context.scored(
                magic,
                enemy_player.position,
                cost,
                1.0 / cost as f64,
                RULE_ID,
                format!(
                    "{} finishes the enemy player at {} hp.",
                    magic.name(),
                    enemy_player.hp
                ),
            ));
        }
        scored_play::best_score(candidates)
    }
}
