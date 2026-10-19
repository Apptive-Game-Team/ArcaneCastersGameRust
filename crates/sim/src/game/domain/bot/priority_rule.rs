//! Port of `J/game/domain/bot/PriorityRule.java`.

use crate::game::domain::bot::bot_capability::BotCapability;
use crate::game::domain::bot::scored_play::ScoredPlay;
use crate::game::domain::bot::think_context::ThinkContext;

/// A play the bot makes before weighing value per mana, whenever its situation arises.
///
/// Rules are tried in the order `BotBrain` lists them and the first one that finds a play wins. A
/// rule only runs for a bot whose `BotSkill` has its [`capability`](Self::capability), so a new
/// rule is a new type, a new [`BotCapability`], and an entry in each tier that should know it.
pub trait PriorityRule: Send + Sync {
    /// What a bot must know for this rule to run at all.
    fn capability(&self) -> BotCapability;

    /// The play this rule insists on right now, if its situation is on the field.
    fn find(&self, context: &ThinkContext<'_>) -> Option<ScoredPlay>;
}
