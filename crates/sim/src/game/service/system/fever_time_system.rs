//! Port of `J/game/service/system/FeverTimeSystem.java`.

use tracing::info;

use super::game_system::GameSystem;
use crate::game::service::game_context::GameContext;

/// Starts fever once, when the match clock enters the fever window: both decks draw twice as
/// fast and both sides charge mana twice as fast.
#[derive(Debug, Default)]
pub struct FeverTimeSystem {
    is_fever_time: bool,
}

impl FeverTimeSystem {
    pub fn new() -> Self {
        Self::default()
    }
}

impl GameSystem for FeverTimeSystem {
    fn update(&mut self, game_context: &GameContext) {
        if !self.is_fever_time && game_context.get_game_timer().is_fever_time() {
            info!("[Log] startFeverTime");
            let session_data = game_context.get_game_session_data();
            if let Some(deck) = session_data.left_card_deck.borrow_mut().as_mut() {
                deck.fever();
            }
            if let Some(deck) = session_data.right_card_deck.borrow_mut().as_mut() {
                deck.fever();
            }
            session_data
                .left_player_data
                .borrow_mut()
                .mana_charger
                .update_mana_charge(1.0);
            session_data
                .right_player_data
                .borrow_mut()
                .mana_charger
                .update_mana_charge(1.0);
            self.is_fever_time = true;
        }
    }
}
