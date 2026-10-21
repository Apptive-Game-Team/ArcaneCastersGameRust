//! The in-memory part of `J/game/service/MmrService.java`: `RatingRef` and the static
//! `computeMatchResult`. Reading and storing ratings stays in `ac-data`; the loop only needs the
//! numbers, so it computes the result without a query.

use crate::game::dto::result::result_mmr_dto::ResultMmrDto;
use crate::game::dto::result::result_type::ResultType;

pub const K: f64 = 20.0;
pub const DEFAULT_MMR: i16 = 1000;

/// Java `MmrService.RatingRef`: whose rating it is, where it is stored, and its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RatingRef {
    pub participant_id: i64,
    pub storage_id: i64,
    pub bot: bool,
    pub rating: i16,
}

fn expected_score(rating_a: i32, rating_b: i32) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf(f64::from(rating_b - rating_a) / 400.0))
}

fn compute_new_rating(old_rating: i16, opponent_rating: i16, score: f64) -> i16 {
    let expected = expected_score(i32::from(old_rating), i32::from(opponent_rating));
    let updated = f64::from(old_rating) + K * (score - expected);
    // Math.round(double) is floor(x + 0.5); the narrowing to short wraps.
    (updated + 0.5).floor() as i64 as i16
}

/// `MmrService.computeMatchResult`: the new ratings for a finished match, computed in memory from
/// the ratings both sides had. In a match against a bot only the bot's rating moves; the human
/// keeps theirs.
pub fn compute_match_result(
    rating_ref_a: &RatingRef,
    rating_ref_b: &RatingRef,
    outcome_a: ResultType,
) -> ResultMmrDto {
    let rating_a = rating_ref_a.rating;
    let rating_b = rating_ref_b.rating;
    let score_a = match outcome_a {
        ResultType::Win => 1.0,
        ResultType::Draw => 0.5,
        ResultType::Lose => 0.0,
    };
    let score_b = 1.0 - score_a;
    let computed_a = compute_new_rating(rating_a, rating_b, score_a);
    let computed_b = compute_new_rating(rating_b, rating_a, score_b);

    let bot_match = rating_ref_a.bot || rating_ref_b.bot;
    ResultMmrDto {
        last_left_mmr: rating_a,
        last_right_mmr: rating_b,
        new_left_mmr: if bot_match && !rating_ref_a.bot {
            rating_a
        } else {
            computed_a
        },
        new_right_mmr: if bot_match && !rating_ref_b.bot {
            rating_b
        } else {
            computed_b
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn human(id: i64, rating: i16) -> RatingRef {
        RatingRef {
            participant_id: id,
            storage_id: id,
            bot: false,
            rating,
        }
    }

    fn bot(id: i64, rating: i16) -> RatingRef {
        RatingRef {
            participant_id: id,
            storage_id: id,
            bot: true,
            rating,
        }
    }

    #[test]
    fn a_win_of_1200_over_1000_moves_to_1205_and_995() {
        let result = compute_match_result(&human(1, 1200), &human(2, 1000), ResultType::Win);
        assert_eq!(
            result,
            ResultMmrDto {
                last_left_mmr: 1200,
                last_right_mmr: 1000,
                new_left_mmr: 1205,
                new_right_mmr: 995,
            }
        );
    }

    #[test]
    fn a_draw_between_equal_ratings_changes_nothing() {
        let result = compute_match_result(&human(1, 1000), &human(2, 1000), ResultType::Draw);
        assert_eq!((result.new_left_mmr, result.new_right_mmr), (1000, 1000));
    }

    #[test]
    fn only_the_bot_moves_in_a_bot_match() {
        let result = compute_match_result(&human(1, 1000), &bot(-1, 1000), ResultType::Win);
        assert_eq!((result.new_left_mmr, result.new_right_mmr), (1000, 990));
        let result = compute_match_result(&bot(-1, 1000), &human(1, 1000), ResultType::Lose);
        assert_eq!((result.new_left_mmr, result.new_right_mmr), (990, 1000));
    }
}
