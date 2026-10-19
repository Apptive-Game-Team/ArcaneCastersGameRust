//! Port of `J/game/domain/bot/BoardValue.java`.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use tracing::debug;

use crate::game::domain::bot::bot_magic::BotMagicCatalog;
use crate::game::domain::bot::bot_spell_stats::{BotSpellStats, UNKNOWN_MANA_COST};
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameters::Parameters;
use crate::game::dto::Master;
use crate::game::service::bot::tag_catalog::to_game_object_name;

/// Charged for a unit whose summoning magic is unknown. Free rather than guessed: over-pricing
/// the enemy board would let the hospitality bot summon something stronger than the rule
/// intends, while under-pricing only makes it play weaker.
pub const UNKNOWN_COST: i32 = 0;

/// What a side's board is worth, priced in the mana that was spent to put it there.
///
/// Counting bodies would call a two-mana critter and a twelve-mana golem the same thing, which is
/// no basis for "stay weaker than what they have out". Mana is the game's own measure of
/// investment, the bot already reasons in it, and it follows balance changes on its own - unlike
/// a per-unit strength number, which would be one more hand-maintained value to forget when a
/// unit is added.
///
/// Prices come from the magics that declare a summon: the magic that puts a prefab on the field
/// is the only thing that reliably knows it does. Matching game objects to magics by name does
/// not work - `ember_spirit_swarm` summons `ember_spirit`, and most of what actually stands on
/// the field has no magic of its own name at all.
///
/// A body is worth what it cost scaled by the health it has left. A tower on its last sliver is
/// not the wall it was bought as, and without this the hospitality bot keeps its whole allowance
/// against an enemy board that is already gone, and re-summons every time its own units die.
pub struct BoardValue {
    cost_by_prefab: HashMap<PrefabType, i32>,
    parameters: Parameters,
}

impl BoardValue {
    pub fn new(
        magic_catalog: &dyn BotMagicCatalog,
        spell_stats: &BotSpellStats,
        parameters: Parameters,
    ) -> Self {
        Self {
            cost_by_prefab: price_every_summon(magic_catalog, spell_stats),
            parameters,
        }
    }

    /// Mana the given side has standing on the field. The player core is not something anyone
    /// summoned.
    pub fn mana_on_field(&self, objects: &[BotVisibleObject], side: Master) -> i32 {
        let mut total = 0;
        for object in objects {
            if object.master != side || object.r#type == PrefabType::Player || !object.targetable {
                continue;
            }
            // Math.round(double) is floor(x + 0.5)
            total += (self.mana_cost_of(object.r#type) as f64 * self.health_fraction(object) + 0.5)
                .floor() as i32;
        }
        total
    }

    /// How much of the unit is left, from 0 to 1. Falls back to whole when the prefab has no hp
    /// parameter to compare against: pretending an unknown unit is nearly dead would hand the
    /// hospitality bot room it has not earned.
    fn health_fraction(&self, object: &BotVisibleObject) -> f64 {
        let max_hp =
            self.parameters
                .get_value_or_default(to_game_object_name(object.r#type), "hp", 0.0);
        if max_hp <= 0.0 {
            return 1.0;
        }
        (object.hp as f64 / max_hp).clamp(0.0, 1.0)
    }

    /// Mana one body of this prefab represents, or [`UNKNOWN_COST`] when nothing summons it.
    pub fn mana_cost_of(&self, prefab_type: PrefabType) -> i32 {
        self.cost_by_prefab
            .get(&prefab_type)
            .copied()
            .unwrap_or(UNKNOWN_COST)
    }
}

/// One body's share of what its magic cost. Dividing by the quantity is what keeps a swarm from
/// pricing as its whole cost per body; five bodies from one twenty-mana cast are worth twenty
/// together, not a hundred.
fn price_every_summon(
    magic_catalog: &dyn BotMagicCatalog,
    spell_stats: &BotSpellStats,
) -> HashMap<PrefabType, i32> {
    let mut prices: HashMap<PrefabType, i32> = HashMap::new();
    // Java catches RuntimeException here: a catalogue that cannot load prices nothing.
    let priced = catch_unwind(AssertUnwindSafe(|| {
        for magic in magic_catalog.get_all_magics() {
            let Some(summoning) = magic.summoning() else {
                continue;
            };

            let cast_cost = spell_stats.mana_cost(magic.as_ref());
            if cast_cost >= UNKNOWN_MANA_COST {
                continue;
            }

            let quantity = summoning.quantity.max(1);
            let share = cast_cost / quantity;
            prices
                .entry(summoning.prefab)
                .and_modify(|price| *price = (*price).min(share))
                .or_insert(share);
        }
    }));
    if priced.is_err() {
        debug!("[BoardValue] Could not price the summon catalogue; every unit counts as free");
    }
    prices
}
