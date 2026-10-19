//! Port of `J/game/domain/PlayerData.java`.

use tracing::trace;

use crate::game::service::mana_charger::ManaCharger;

pub const MAX_CARD_NUM: usize = 6;

/// One side's mana, hp and hand. Mutated only by the loop thread, so the check-then-act methods
/// need no locking, and the bot reads a copy taken by `BotEye::observe` rather than these fields.
#[derive(Debug, Clone)]
pub struct PlayerData {
    pub mana_charger: ManaCharger,
    pub mana: i32,
    pub hp: i32,
    /// A card in hand is one magic, held as its magics.id.
    pub cards: Vec<i64>,
}

impl PlayerData {
    pub fn new(mana_charger: ManaCharger) -> Self {
        Self {
            mana_charger,
            mana: 0,
            hp: 0,
            cards: Vec::new(),
        }
    }

    /// charge mana up to max
    pub fn add_mana(&mut self, delta: i32, max: i32) {
        self.mana = (self.mana + delta).min(max);
    }

    pub fn spend_mana(&mut self, cost: i32) -> bool {
        if self.mana < cost {
            return false;
        }
        self.mana -= cost;
        true
    }

    /// validate and add card
    pub fn add_card(&mut self, magic_id: i64) -> bool {
        if MAX_CARD_NUM > self.cards.len() {
            self.cards.push(magic_id);
            return true;
        }
        false
    }

    /// The mana cost belongs to the magic, so the caller reads it and passes it in; PlayerData
    /// only decides whether the hand holds the card and whether the pool covers the cost.
    pub fn valid_card_use(&self, magic_id: i64, mana_cost: i32) -> bool {
        if !self.cards.contains(&magic_id) {
            trace!("hand: {:?}, trying magic {}", self.cards, magic_id);
            return false;
        }
        mana_cost <= self.mana
    }

    /// validate and use one card
    pub fn use_card(&mut self, magic_id: i64, mana_cost: i32) -> bool {
        if !self.valid_card_use(magic_id, mana_cost) {
            return false;
        }

        // List.remove(Long.valueOf(id)): the first occurrence
        if let Some(index) = self.cards.iter().position(|card| *card == magic_id) {
            self.cards.remove(index);
        }
        self.mana -= mana_cost;
        true
    }
}
