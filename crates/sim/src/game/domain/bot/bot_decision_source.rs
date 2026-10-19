//! Port of `J/game/domain/bot/BotDecisionSource.java`.

use crate::game::domain::bot::bot_brain::InputDecision;
use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::parameters::Parameters;
use crate::game::dto::Master;

/// Where a `BotAgent` gets its next cast from.
///
/// Called on the shared bot executor, whose rejection policy runs the tick on the game loop
/// thread, so an implementation must return quickly and never wait on the network. `None` means
/// the bot does nothing this tick.
pub trait BotDecisionSource: Send + Sync {
    fn think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision>;
}
