//! Port of `J/game/service/CardDeck.java`.

use std::collections::VecDeque;

use tracing::debug;

use crate::game::domain::player_data::{MAX_CARD_NUM, PlayerData};
use crate::game::domain::stat::Stat;
use crate::game::dto::card_info_dto::CardInfoDto;
use crate::game::util::collections;
use crate::game::util::interval_timer::IntervalTimer;
use crate::game::util::random::JavaRandom;

const CARD_DRAW_INTERVAL: f32 = 1.0;

/// Where a drawn card is reported: Java's `CardInfoDto.addCard`. The protocol track implements
/// it for `CardInfoDto`.
pub trait CardSink {
    fn add_card(&mut self, magic_id: i64);
}

impl CardSink for Vec<i64> {
    fn add_card(&mut self, magic_id: i64) {
        self.push(magic_id);
    }
}

impl CardSink for CardInfoDto {
    fn add_card(&mut self, magic_id: i64) {
        CardInfoDto::add_card(self, magic_id);
    }
}

/// The deck of one side. A card is one magic, held as its magics.id.
#[derive(Debug, Clone)]
pub struct CardDeck {
    card_draw_interval: Stat,
    // Kept across fever, which shortens the interval: the time already waited counts toward the
    // shorter interval instead of the draw phase jumping.
    draw_timer: IntervalTimer,
    cards: VecDeque<i64>,
}

impl CardDeck {
    /// `new CardDeck(cards)`: Java seeds the shuffle with `System.nanoTime()`.
    pub fn new(cards: &[i64]) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as i64)
            .unwrap_or(0);
        Self::with_seed(cards, seed)
    }

    /// `new CardDeck(cards, shuffleSeed)`: `Collections.shuffle(cards, new Random(seed))`, the
    /// same order Java produces for the same seed.
    pub fn with_seed(cards: &[i64], shuffle_seed: i64) -> Self {
        let mut shuffled_cards = cards.to_vec();
        collections::shuffle(&mut shuffled_cards, &mut JavaRandom::new(shuffle_seed));
        debug!(
            "[CardDeck] shuffled {} cards with seed={}",
            shuffled_cards.len(),
            shuffle_seed
        );
        Self {
            card_draw_interval: Stat::new(CARD_DRAW_INTERVAL),
            draw_timer: IntervalTimer::new(),
            cards: shuffled_cards.into(),
        }
    }

    pub fn return_card(&mut self, magic_id: i64) {
        self.cards.push_back(magic_id);
    }

    /// called every frame; draws once per cardDrawInterval of game time
    pub fn draw_card(
        &mut self,
        player: &mut PlayerData,
        card_info: &mut dyn CardSink,
        delta_time: f32,
    ) {
        let draws = self
            .draw_timer
            .advance(delta_time, self.card_draw_interval.total());
        for _ in 0..draws {
            self.draw_one(player, card_info);
        }
    }

    // takes the next card and reports it to the player data and the frame DTO
    fn draw_one(&mut self, player: &mut PlayerData, card_info: &mut dyn CardSink) {
        if self.cards.is_empty() || player.cards.len() >= MAX_CARD_NUM {
            return;
        }

        let Some(card) = self.cards.pop_front() else {
            return;
        };

        if player.add_card(card) {
            card_info.add_card(card);
        }
    }

    /// only use for debug
    pub fn set_cards(&mut self, cards: &[i64]) {
        self.cards.clear();
        self.cards.extend(cards);
    }

    /// The cards left, in draw order.
    pub fn remaining_cards(&self) -> Vec<i64> {
        self.cards.iter().copied().collect()
    }

    pub fn fever(&mut self) {
        self.card_draw_interval.add_percent(-0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::service::mana_charger::ManaCharger;

    fn large_deck() -> Vec<i64> {
        (1..=1_000).collect()
    }

    fn player() -> PlayerData {
        PlayerData::new(ManaCharger::with_max_mana(10))
    }

    // One card a second for 30 s, then fever halves the interval: 30 + 60 cards.
    #[test]
    fn draws_the_same_cards_in_a_minute_with_fever_halfway_at_any_tick_rate() {
        for tick_rate in [20, 60] {
            let mut deck = CardDeck::with_seed(&large_deck(), 1);
            let mut player = player();
            let delta_time = 1.0 / tick_rate as f32;
            let mut drawn = 0;

            for frame in 1..=60 * tick_rate {
                if frame == 30 * tick_rate + 1 {
                    deck.fever();
                }
                deck.draw_card(&mut player, &mut Vec::new(), delta_time);
                // Played straight away, so the hand limit never holds a draw back.
                drawn += player.cards.len();
                player.cards.clear();
            }

            assert_eq!(drawn, 90, "tick rate {tick_rate}");
        }
    }

    #[test]
    fn draws_the_first_card_after_one_second() {
        for tick_rate in [20, 60] {
            let mut deck = CardDeck::with_seed(&large_deck(), 1);
            let mut player = player();
            let delta_time = 1.0 / tick_rate as f32;

            for _ in 1..tick_rate {
                deck.draw_card(&mut player, &mut Vec::new(), delta_time);
            }
            assert!(player.cards.is_empty());

            deck.draw_card(&mut player, &mut Vec::new(), delta_time);
            assert_eq!(player.cards.len(), 1);
        }
    }

    // Fever shortens the interval mid-wait: the time already waited counts toward the new one.
    #[test]
    fn keeps_the_time_already_waited_when_fever_starts() {
        for tick_rate in [20, 60] {
            let mut deck = CardDeck::with_seed(&large_deck(), 1);
            let mut player = player();
            let delta_time = 1.0 / tick_rate as f32;

            // 0.3 s into the first interval, then fever: the next card is due 0.2 s later.
            let frames_before_fever = tick_rate * 3 / 10;
            for _ in 0..frames_before_fever {
                deck.draw_card(&mut player, &mut Vec::new(), delta_time);
            }
            deck.fever();
            let mut frames_until_draw = 0;
            while player.cards.is_empty() {
                deck.draw_card(&mut player, &mut Vec::new(), delta_time);
                frames_until_draw += 1;
            }

            assert_eq!(frames_until_draw, tick_rate / 5, "tick rate {tick_rate}");
        }
    }

    // Collections.shuffle(1..=10, new Random(1)) on OpenJDK 21
    #[test]
    fn shuffles_like_java_and_draws_in_order() {
        let cards: Vec<i64> = (1..=10).collect();
        let mut deck = CardDeck::with_seed(&cards, 1);
        assert_eq!(deck.remaining_cards(), [7, 10, 8, 9, 5, 3, 1, 4, 2, 6]);

        let mut player = player();
        let mut drawn = Vec::new();
        deck.draw_card(&mut player, &mut drawn, 2.0);
        assert_eq!(drawn, [7, 10]);
        assert_eq!(player.cards, [7, 10]);
    }
}
