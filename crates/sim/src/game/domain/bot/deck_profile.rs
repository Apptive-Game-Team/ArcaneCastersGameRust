//! Port of `J/game/domain/bot/DeckProfile.java`.

use crate::game::domain::bot::bot_magic::BotMagicCatalog;
use crate::game::domain::bot::bot_spell_stats::{BotSpellStats, UNKNOWN_MANA_COST};
use crate::game::domain::bot::card_role::CardRole;
use crate::game::domain::bot::game_planner;

pub const WAVE_DECK_MIN_BIG: i32 = 3;

/// What the bot's whole deck is built for, read once per match from every card in it.
///
/// The hand holds six cards, so a plan read off the hand changes with every draw. The deck does
/// not. Measured on mirror decks against the plain scorer:
///
/// - A deck with [`WAVE_DECK_MIN_BIG`] or more fighter cards of at least
///   [`game_planner::WAVE_CARD_COST`] mana (two evil_ent and two cloud_dragon of 80) won 18 and 21
///   of 24 by saving for them and releasing them together; the plain scorer never saves, so it
///   barely cast them.
/// - A deck of cheap fighters lost by any saving: holding mana for them, the bot cast its 10 mana
///   spells 2 times a game instead of 6 and won 1 of 25. It plays as cast-on-sight.
///
/// `cards`: cards in the deck, copies counted; 0 when the deck is unknown. `big_fighters`: fighter
/// cards of at least [`game_planner::WAVE_CARD_COST`] mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckProfile {
    pub cards: i32,
    pub big_fighters: i32,
}

impl DeckProfile {
    pub const UNKNOWN: DeckProfile = DeckProfile {
        cards: 0,
        big_fighters: 0,
    };

    pub fn known(&self) -> bool {
        self.cards > 0
    }

    /// Whether saving for a wave of fighters pays off with this deck.
    pub fn waves_pay_off(&self) -> bool {
        self.big_fighters >= WAVE_DECK_MIN_BIG
    }

    pub fn of(
        deck_cards: &[i64],
        magic_catalog: &dyn BotMagicCatalog,
        spell_stats: &BotSpellStats,
    ) -> Self {
        if deck_cards.is_empty() {
            return Self::UNKNOWN;
        }
        let mut big = 0;
        for magic_id in deck_cards {
            let Some(magic) = magic_catalog.get_magic(*magic_id) else {
                continue;
            };
            if magic.summoning().is_some()
                && CardRole::of(magic.as_ref()) == Some(CardRole::Fighter)
            {
                let cost = spell_stats.mana_cost(magic.as_ref());
                if (game_planner::WAVE_CARD_COST..UNKNOWN_MANA_COST).contains(&cost) {
                    big += 1;
                }
            }
        }
        Self {
            cards: deck_cards.len() as i32,
            big_fighters: big,
        }
    }
}
