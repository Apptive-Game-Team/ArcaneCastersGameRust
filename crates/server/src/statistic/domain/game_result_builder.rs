//! Port of `J/statistic/domain/GameResultBuilder.java`.

use std::time::Instant;

use ac_data::statistic::game_result::{
    GameOutcome, GameResult, SessionType, StatisticDeck, StatisticMagic, UpdateTimeStatistic,
};
use ac_sim::game::dto::Master;

use crate::deck::service::deck_service::CardDto;

// Statistic name for the interval between the start of two consecutive frames. Unlike the
// per-GameSystem entries this measures scheduling, not CPU work.
pub const FRAME_STATISTIC_NAME: &str = "Frame";

// Statistic name for the one frame that never finished when the watchdog reaped a stalled
// session. Frame intervals are recorded when the NEXT frame starts, so the stall itself would
// otherwise be invisible; it is kept out of the Frame series so the healthy-frame min/max/mean
// stay uncontaminated.
pub const STALLED_FRAME_STATISTIC_NAME: &str = "StalledFrame";

#[derive(Debug, Clone)]
pub struct GameResultBuilder {
    left_user_id: i64,
    right_user_id: i64,
    deck_dtos: Vec<StatisticDeck>,
    magic_dtos: Vec<StatisticMagic>,
    // Java keeps a HashMap; the rows keep the order each name was first seen.
    update_time_statistics: Vec<(String, UpdateTimeStatistic)>,
    start_time: Instant,
    last_frame_start: Option<Instant>,
}

impl GameResultBuilder {
    pub fn begin_play(&mut self, now: Instant) {
        self.start_time = now;
        self.last_frame_start = None;
    }

    pub fn new(left_user_id: i64, right_user_id: i64) -> Self {
        Self {
            left_user_id,
            right_user_id,
            deck_dtos: Vec::new(),
            magic_dtos: Vec::new(),
            update_time_statistics: Vec::new(),
            start_time: Instant::now(),
            last_frame_start: None,
        }
    }

    pub fn add_interval(&mut self, name: &str, interval_nanos: i64) {
        let index = match self
            .update_time_statistics
            .iter()
            .position(|(existing, _)| existing == name)
        {
            Some(index) => index,
            None => {
                self.update_time_statistics
                    .push((name.to_string(), UpdateTimeStatistic::default()));
                self.update_time_statistics.len() - 1
            }
        };
        self.update_time_statistics[index]
            .1
            .add_interval(interval_nanos);
    }

    // The first frame has no predecessor, so there is no interval to record yet.
    pub fn record_frame_start(&mut self, now: Instant) {
        let previous = self.last_frame_start.replace(now);
        if let Some(previous) = previous {
            self.add_interval(FRAME_STATISTIC_NAME, nanos_between(previous, now));
        }
    }

    pub fn record_deck(&mut self, user_id: i64, deck_cards: &[CardDto]) {
        let mut counts: Vec<(i64, i32)> = Vec::new();
        for card in deck_cards {
            match counts.iter_mut().find(|(magic_id, _)| *magic_id == card.id) {
                Some((_, count)) => *count += 1,
                None => counts.push((card.id, 1)),
            }
        }

        for (magic_id, count) in counts {
            match self
                .deck_dtos
                .iter()
                .position(|deck| deck.magic_id == magic_id && deck.user_id == user_id)
            {
                Some(index) => {
                    let old = self.deck_dtos.remove(index);
                    self.deck_dtos.push(StatisticDeck {
                        magic_id,
                        user_id,
                        count: old.count + count,
                    });
                }
                None => self.deck_dtos.push(StatisticDeck {
                    magic_id,
                    user_id,
                    count,
                }),
            }
        }
    }

    pub fn record_magic(&mut self, user_id: i64, magic_id: i64) {
        match self
            .magic_dtos
            .iter_mut()
            .find(|magic| magic.user_id == user_id && magic.magic_id == magic_id)
        {
            Some(magic) => magic.count += 1,
            None => self.magic_dtos.push(StatisticMagic {
                magic_id,
                user_id,
                count: 1,
            }),
        }
    }

    pub fn build(&self, loser: Option<Master>, session_type: SessionType) -> GameResult {
        match loser {
            Some(Master::RightPlayer) => self.build_outcome(
                session_type,
                GameOutcome::Win,
                Some(self.left_user_id),
                Some(self.right_user_id),
            ),
            Some(Master::LeftPlayer) => self.build_outcome(
                session_type,
                GameOutcome::Win,
                Some(self.right_user_id),
                Some(self.left_user_id),
            ),
            _ => self.build_outcome(session_type, GameOutcome::Draw, None, None),
        }
    }

    // For sessions the watchdog force-ends: flushes whatever accumulated up to the stall, so the
    // frame statistics survive as evidence of how the loop degraded.
    pub fn build_abandoned(&mut self, session_type: SessionType, now: Instant) -> GameResult {
        if let Some(last_frame_start) = self.last_frame_start {
            self.add_interval(
                STALLED_FRAME_STATISTIC_NAME,
                nanos_between(last_frame_start, now),
            );
        }
        self.build_outcome(session_type, GameOutcome::Abandoned, None, None)
    }

    fn build_outcome(
        &self,
        session_type: SessionType,
        outcome: GameOutcome,
        win_user_id: Option<i64>,
        loss_user_id: Option<i64>,
    ) -> GameResult {
        let duration = self.start_time.elapsed();
        GameResult {
            session_type,
            outcome,
            win_user_id,
            loss_user_id,
            duration_seconds: duration.as_secs() as i64,
            duration_millis: duration.as_millis() as i64,
            decks: self.deck_dtos.clone(),
            magics: self.magic_dtos.clone(),
            update_times: self.update_time_statistics.clone(),
        }
    }

    pub fn update_time_statistic(&self, name: &str) -> Option<&UpdateTimeStatistic> {
        self.update_time_statistics
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, statistic)| statistic)
    }
}

fn nanos_between(earlier: Instant, later: Instant) -> i64 {
    later.saturating_duration_since(earlier).as_nanos() as i64
}

#[cfg(test)]
mod tests {
    //! `GameResultBuilderTest`.

    use std::time::Duration;

    use super::*;

    fn card(id: i64) -> CardDto {
        CardDto {
            id,
            name: format!("magic-{id}"),
        }
    }

    #[test]
    fn preparation_wait_does_not_count_toward_match_duration() {
        let mut builder = GameResultBuilder::new(1, 2);
        builder.start_time = Instant::now() - Duration::from_secs(180);
        builder.begin_play(Instant::now());
        let result = builder.build(None, SessionType::Pvp);
        assert!(result.duration_seconds < 1);
    }

    #[test]
    fn records_nothing_for_the_first_frame_because_there_is_no_preceding_frame() {
        let mut builder = GameResultBuilder::new(1, 2);
        builder.record_frame_start(Instant::now());
        assert!(
            builder
                .update_time_statistic(FRAME_STATISTIC_NAME)
                .is_none()
        );
    }

    #[test]
    fn records_the_gap_between_consecutive_frames_under_the_frame_key() {
        let mut builder = GameResultBuilder::new(1, 2);
        let start = Instant::now();
        builder.record_frame_start(start);
        builder.record_frame_start(start + Duration::from_millis(50));
        let frame = builder.update_time_statistic(FRAME_STATISTIC_NAME).unwrap();
        assert_eq!(frame.frame_num, 1);
        assert_eq!(frame.min_interval, 50_000_000);
        assert_eq!(frame.max_interval, 50_000_000);
    }

    #[test]
    fn aggregates_every_later_frame_so_a_degraded_frame_rate_shows_up_in_the_maximum() {
        let mut builder = GameResultBuilder::new(1, 2);
        let start = Instant::now();
        builder.record_frame_start(start);
        builder.record_frame_start(start + Duration::from_millis(50));
        builder.record_frame_start(start + Duration::from_millis(100));
        builder.record_frame_start(start + Duration::from_millis(300));
        let frame = builder.update_time_statistic(FRAME_STATISTIC_NAME).unwrap();
        assert_eq!(frame.frame_num, 3);
        assert_eq!(frame.min_interval, 50_000_000);
        assert_eq!(frame.max_interval, 200_000_000);
    }

    #[test]
    fn keeps_frame_intervals_separate_from_per_system_durations() {
        let mut builder = GameResultBuilder::new(1, 2);
        let start = Instant::now();
        builder.record_frame_start(start);
        builder.add_interval("PhysicSystem", 1_000);
        builder.record_frame_start(start + Duration::from_millis(50));
        let result = builder.build(None, SessionType::Pvp);
        let names: Vec<&str> = result
            .update_times
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, ["PhysicSystem", FRAME_STATISTIC_NAME]);
    }

    #[test]
    fn abandoned_build_records_the_unfinished_frame_as_stalled_frame() {
        let mut builder = GameResultBuilder::new(1, 2);
        let start = Instant::now();
        builder.record_frame_start(start);
        let result =
            builder.build_abandoned(SessionType::Practice, start + Duration::from_secs(12));
        assert_eq!(result.outcome, GameOutcome::Abandoned);
        assert_eq!(result.win_user_id, None);
        let stalled = builder
            .update_time_statistic(STALLED_FRAME_STATISTIC_NAME)
            .unwrap();
        assert_eq!(stalled.max_interval, 12_000_000_000);
        assert!(
            builder
                .update_time_statistic(FRAME_STATISTIC_NAME)
                .is_none()
        );
    }

    #[test]
    fn draw_build_keeps_result_without_winner() {
        let builder = GameResultBuilder::new(1, 2);
        let result = builder.build(None, SessionType::Pvp);
        assert_eq!(result.outcome, GameOutcome::Draw);
        assert_eq!(result.win_user_id, None);
        assert_eq!(result.loss_user_id, None);
    }

    #[test]
    fn a_win_names_the_winner_and_the_loser() {
        let builder = GameResultBuilder::new(1, 2);
        let result = builder.build(Some(Master::LeftPlayer), SessionType::Pvp);
        assert_eq!(result.outcome, GameOutcome::Win);
        assert_eq!(result.win_user_id, Some(2));
        assert_eq!(result.loss_user_id, Some(1));
    }

    #[test]
    fn counts_deck_copies_and_casts_per_user() {
        let mut builder = GameResultBuilder::new(1, 2);
        builder.record_deck(1, &[card(10), card(10), card(11)]);
        builder.record_deck(1, &[card(10)]);
        builder.record_magic(1, 10);
        builder.record_magic(1, 10);
        builder.record_magic(2, 10);
        let result = builder.build(None, SessionType::Pvp);
        assert!(result.decks.contains(&StatisticDeck {
            magic_id: 10,
            user_id: 1,
            count: 3
        }));
        assert!(result.decks.contains(&StatisticDeck {
            magic_id: 11,
            user_id: 1,
            count: 1
        }));
        assert_eq!(result.magics[0].count, 2);
        assert_eq!(result.magics[1].user_id, 2);
    }
}
