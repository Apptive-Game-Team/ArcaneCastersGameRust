//! Port of `J/game/domain/bot/RuleDecisionSource.java`.

use crate::game::domain::bot::bot_brain::{BotBrain, InputDecision};
use crate::game::domain::bot::bot_decision_source::BotDecisionSource;
use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::parameters::Parameters;
use crate::game::dto::Master;

/// The rule-based [`BotBrain`], unchanged, behind the [`BotDecisionSource`] contract.
pub struct RuleDecisionSource {
    bot_brain: BotBrain,
}

impl RuleDecisionSource {
    pub fn new(bot_brain: BotBrain) -> Self {
        Self { bot_brain }
    }

    pub fn bot_brain(&self) -> &BotBrain {
        &self.bot_brain
    }
}

impl BotDecisionSource for RuleDecisionSource {
    fn think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        self.bot_brain
            .think_overdue(bot_eye, parameters, bot_side, overdue)
    }
}
