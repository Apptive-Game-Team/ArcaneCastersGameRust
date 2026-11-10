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
    /// 게임 루프에서 공개 관측을 복사합니다. 네트워크 대기는 허용하지 않습니다.
    fn observe(&self, _context: &crate::game::service::game_context::GameContext, _side: Master) {}

    /// 비동기 응답이 생각 시간 동안 만료되었으면 실행하지 않습니다.
    fn decision_is_current(&self, _decision: &InputDecision) -> bool {
        true
    }

    fn think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision>;
}
