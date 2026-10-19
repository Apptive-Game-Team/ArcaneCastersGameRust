//! Port of `J/deck/service/DeckService.java`, the parts a session needs.

use std::collections::HashMap;
use std::sync::Arc;

use ac_data::deck::deck_repository::CardsDto;
use ac_data::{DataError, DataResult};

use crate::store::GameStore;

// Same contract as the lobby's DeckValidator.DECK_CARD_COUNT: both servers must agree on how many
// cards one deck holds, so change them together.
pub const DECK_CARD_COUNT: usize = 15;

/// Java `CardDto`: one physical card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDto {
    pub id: i64,
    pub name: String,
}

impl From<&CardsDto> for CardDto {
    fn from(cards: &CardsDto) -> Self {
        CardDto {
            id: cards.id,
            name: cards.name.clone(),
        }
    }
}

#[derive(Clone)]
pub struct DeckService {
    store: Arc<dyn GameStore>,
}

impl DeckService {
    pub fn new(store: Arc<dyn GameStore>) -> Self {
        Self { store }
    }

    /// The deck as it is dealt: one entry per physical card, each entry a magics.id.
    pub fn get_selected_cards(&self, user_id: i64) -> DataResult<Vec<i64>> {
        Ok(map_to_magic_ids(&self.store.get_selected_deck(user_id)?))
    }

    pub fn get_participant_cards(&self, participant_id: i64) -> DataResult<Vec<i64>> {
        self.get_selected_cards(participant_id)
    }

    /// The lobby's matchmaking snapshot when it sent one, the selected deck otherwise.
    pub fn get_participant_cards_with_snapshot(
        &self,
        participant_id: i64,
        deck_snapshot: Option<&[i64]>,
    ) -> DataResult<Vec<i64>> {
        let Some(deck_snapshot) = deck_snapshot else {
            return self.get_participant_cards(participant_id);
        };
        self.validate_deck_snapshot(deck_snapshot)?;
        Ok(deck_snapshot.to_vec())
    }

    pub fn get_cards_by_magic_ids(&self, magic_ids: &[i64]) -> DataResult<Vec<CardDto>> {
        let mut distinct: Vec<i64> = Vec::new();
        for magic_id in magic_ids {
            if !distinct.contains(magic_id) {
                distinct.push(*magic_id);
            }
        }
        let cards: HashMap<i64, CardDto> = self
            .store
            .get_magics(&distinct)?
            .iter()
            .map(|cards| (cards.id, CardDto::from(cards)))
            .collect();
        if cards.len() != distinct.len() {
            return Err(DataError::InvalidArgument(
                "Deck contains an unknown magic".to_string(),
            ));
        }
        Ok(magic_ids
            .iter()
            .filter_map(|magic_id| cards.get(magic_id).cloned())
            .collect())
    }

    // Card count and magic existence are all this server can check. There is no copy limit any
    // more - fifteen copies of one magic is a legal deck - and ownership is the lobby's check.
    fn validate_deck_snapshot(&self, magic_ids: &[i64]) -> DataResult<()> {
        if magic_ids.len() != DECK_CARD_COUNT {
            return Err(DataError::InvalidArgument(format!(
                "Deck must contain exactly {DECK_CARD_COUNT} cards"
            )));
        }
        self.get_cards_by_magic_ids(magic_ids)?;
        Ok(())
    }
}

fn map_to_magic_ids(cards: &[CardsDto]) -> Vec<i64> {
    cards
        .iter()
        .flat_map(|cards| std::iter::repeat_n(cards.id, cards.count.max(0) as usize))
        .collect()
}
