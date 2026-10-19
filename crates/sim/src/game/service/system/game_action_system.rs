//! Port of `J/game/service/system/GameActionSystem.java`.

use super::game_system::GameSystem;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Default)]
pub struct GameActionSystem;

impl GameSystem for GameActionSystem {
    fn update(&mut self, game_context: &GameContext) {
        game_context.drain_actions();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drains_queued_actions_during_its_update() {
        let context = GameContext::for_test();
        context.submit_action("frame", |context: &GameContext| {
            context.increment_frame_num()
        });

        GameActionSystem.update(&context);

        assert_eq!(context.get_frame_num(), 1);
        assert_eq!(context.pending_action_count(), 0);
    }
}
