//! Port of `J/game/domain/bot/SeedSpiritComboRule.java`.

use crate::game::domain::bot::bot_capability::BotCapability;
use crate::game::domain::bot::bot_magic::BotMagicKind;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::priority_rule::PriorityRule;
use crate::game::domain::bot::scored_play::{self, ScoredPlay};
use crate::game::domain::bot::think_context::ThinkContext;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

pub const RULE_ID: &str = "combo.seed-spirit";

/// Vine Toss or Overgrowth onto an allied SeedSpirit, which is what grows it.
pub struct SeedSpiritComboRule;

impl PriorityRule for SeedSpiritComboRule {
    fn capability(&self) -> BotCapability {
        BotCapability::SeedSpiritCombo
    }

    fn find(&self, context: &ThinkContext<'_>) -> Option<ScoredPlay> {
        let seed_spirits: Vec<&BotVisibleObject> = context
            .objects
            .iter()
            .filter(|object| object.master == context.bot_side)
            .filter(|object| object.targetable)
            .filter(|object| object.r#type == PrefabType::SeedSpirit)
            .collect();
        if seed_spirits.is_empty() {
            return None;
        }

        let mut candidates: Vec<ScoredPlay> = Vec::new();
        for magic in context.hand {
            if !matches!(
                magic.kind(),
                BotMagicKind::VineToss | BotMagicKind::Overgrowth
            ) {
                continue;
            }
            let cost = context.spell_stats.mana_cost(magic.as_ref());
            if cost > context.mana {
                continue;
            }
            let cast_range = context.spell_stats.cast_range(magic.as_ref());
            for seed_spirit in &seed_spirits {
                if seed_spirit.position.distance(context.player_pos) > cast_range {
                    continue;
                }
                let magic_name = magic.class_name();
                candidates.push(context.scored(
                    magic,
                    seed_spirit.position,
                    cost,
                    1.0 / cost as f64,
                    RULE_ID,
                    format!(
                        "{} targets allied SeedSpirit {}.",
                        magic_name, seed_spirit.id
                    ),
                ));
            }
        }
        scored_play::best_noisy(candidates)
    }
}
