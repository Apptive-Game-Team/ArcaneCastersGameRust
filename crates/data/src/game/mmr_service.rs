use sqlx::PgPool;
use tracing::trace;

use crate::auth::user_repository;
use crate::error::DataResult;

const K: f64 = 20.0;
pub const DEFAULT_MMR: i16 = 1000;

/// Java `ResultType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultType {
    Win,
    Lose,
    Draw,
}

/// Java `ResultMmrDto`: ratings before and after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultMmr {
    pub rating_a: i16,
    pub rating_b: i16,
    pub new_a: i16,
    pub new_b: i16,
}

/// Java `MmrService.RatingRef`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RatingRef {
    pub participant_id: i64,
    pub storage_id: i64,
    pub bot: bool,
    pub rating: i16,
}

pub fn expected_score(rating_a: i32, rating_b: i32) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf(f64::from(rating_b - rating_a) / 400.0))
}

/// `Math.round(double)` is `floor(x + 0.5)`, not round-half-away-from-zero.
fn java_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

pub fn compute_new_rating(old_rating: i16, opponent_rating: i16, score: f64) -> i16 {
    let expected = expected_score(i32::from(old_rating), i32::from(opponent_rating));
    let updated = f64::from(old_rating) + K * (score - expected);
    // Java narrows long to short by wrapping.
    java_round(updated) as i16
}

/// The ratings after a match. Bots (negative ids) move. In a match against a bot the human keeps
/// their rating unless `rate_humans_against_bots` (a ranked match the lobby filled with a bot).
pub fn compute_match_ratings(
    rating_a: i16,
    rating_b: i16,
    bot_a: bool,
    bot_b: bool,
    outcome_a: ResultType,
    rate_humans_against_bots: bool,
) -> (i16, i16) {
    let score_a = match outcome_a {
        ResultType::Win => 1.0,
        ResultType::Draw => 0.5,
        ResultType::Lose => 0.0,
    };
    let score_b = 1.0 - score_a;
    let computed_a = compute_new_rating(rating_a, rating_b, score_a);
    let computed_b = compute_new_rating(rating_b, rating_a, score_b);
    let freeze_humans = (bot_a || bot_b) && !rate_humans_against_bots;
    let new_a = if freeze_humans && !bot_a {
        rating_a
    } else {
        computed_a
    };
    let new_b = if freeze_humans && !bot_b {
        rating_b
    } else {
        computed_b
    };
    (new_a, new_b)
}

pub async fn fetch_rating(pool: &PgPool, participant_id: i64) -> DataResult<i16> {
    Ok(resolve_rating_ref(pool, participant_id).await?.rating)
}

pub async fn resolve_rating_ref<'e>(
    db: impl sqlx::PgExecutor<'e>,
    participant_id: i64,
) -> DataResult<RatingRef> {
    let rating = user_repository::get_mmr(db, participant_id)
        .await?
        .unwrap_or(DEFAULT_MMR);
    Ok(RatingRef {
        participant_id,
        storage_id: participant_id,
        bot: participant_id < 0,
        rating,
    })
}

/// Reads both ratings, computes, and writes, all in one transaction like the class-level
/// `@Transactional` of `MmrService`.
pub async fn update_match_result(
    pool: &PgPool,
    user_id_a: i64,
    user_id_b: i64,
    outcome_a: ResultType,
    rate_humans_against_bots: bool,
) -> DataResult<ResultMmr> {
    let mut tx = pool.begin().await?;
    let ref_a = resolve_rating_ref(&mut *tx, user_id_a).await?;
    let ref_b = resolve_rating_ref(&mut *tx, user_id_b).await?;
    let (new_a, new_b) = compute_match_ratings(
        ref_a.rating,
        ref_b.rating,
        ref_a.bot,
        ref_b.bot,
        outcome_a,
        rate_humans_against_bots,
    );

    save_in(&mut tx, &ref_a, &ref_b, new_a, new_b).await?;
    tx.commit().await?;
    trace!(
        "Updated match result for {}: {}, {}: {}",
        user_id_a, new_a, user_id_b, new_b
    );
    Ok(ResultMmr {
        rating_a: ref_a.rating,
        rating_b: ref_b.rating,
        new_a,
        new_b,
    })
}

/// Stores a result computed from these same two references (`MmrService.saveMatchResult`), in
/// one transaction.
///
/// A human's rating is written as the computed value: a player is in one session at a time, so
/// the rating read when the session started is still the stored one. A bot can play several
/// sessions at once, so its rating is moved by the difference instead; writing the computed value
/// would let the last of two overlapping matches erase the first one's change.
///
/// A human rating the result left unchanged is not written, which is how a practice match keeps
/// the human's rating.
pub async fn save_match_result(
    pool: &PgPool,
    ref_a: &RatingRef,
    ref_b: &RatingRef,
    new_a: i16,
    new_b: i16,
) -> DataResult<()> {
    let mut tx = pool.begin().await?;
    save_in(&mut tx, ref_a, ref_b, new_a, new_b).await?;
    tx.commit().await?;
    trace!(
        "Updated match result for {}: {}, {}: {}",
        ref_a.participant_id, new_a, ref_b.participant_id, new_b
    );
    Ok(())
}

async fn save_in(
    tx: &mut sqlx::PgConnection,
    ref_a: &RatingRef,
    ref_b: &RatingRef,
    new_a: i16,
    new_b: i16,
) -> DataResult<()> {
    for (rating_ref, new_rating) in [(ref_a, new_a), (ref_b, new_b)] {
        if rating_ref.bot {
            user_repository::add_mmr(
                &mut *tx,
                rating_ref.storage_id,
                new_rating.wrapping_sub(rating_ref.rating),
                DEFAULT_MMR,
            )
            .await?;
        } else if new_rating != rating_ref.rating {
            user_repository::set_mmr(&mut *tx, rating_ref.storage_id, new_rating).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_ratings_win_gains_ten() {
        assert_eq!(compute_new_rating(1000, 1000, 1.0), 1010);
        assert_eq!(compute_new_rating(1000, 1000, 0.0), 990);
        assert_eq!(compute_new_rating(1000, 1000, 0.5), 1000);
    }

    #[test]
    fn upset_moves_more() {
        // expected for 1000 vs 1400 is 1/11; win => 1000 + 20 * (10/11) = 1018.18
        assert_eq!(compute_new_rating(1000, 1400, 1.0), 1018);
        assert_eq!(compute_new_rating(1400, 1000, 0.0), 1400 - 18);
    }

    #[test]
    fn java_round_matches_math_round() {
        assert_eq!(java_round(2.5), 3);
        assert_eq!(java_round(-2.5), -2);
        assert_eq!(java_round(-2.6), -3);
        assert_eq!(java_round(1009.5), 1010);
    }

    #[test]
    fn human_keeps_rating_against_bot() {
        let (a, b) = compute_match_ratings(1000, 1200, false, true, ResultType::Win, false);
        assert_eq!(a, 1000);
        assert_eq!(b, compute_new_rating(1200, 1000, 0.0));
        let (a, b) = compute_match_ratings(1200, 1000, true, false, ResultType::Lose, false);
        assert_eq!(a, compute_new_rating(1200, 1000, 0.0));
        assert_eq!(b, 1000);
    }

    #[test]
    fn ranked_bot_match_moves_both() {
        let (a, b) = compute_match_ratings(1000, 1000, false, true, ResultType::Win, true);
        assert_eq!((a, b), (1010, 990));
    }

    #[test]
    fn human_vs_human_moves_both() {
        let (a, b) = compute_match_ratings(1000, 1000, false, false, ResultType::Win, true);
        assert_eq!((a, b), (1010, 990));
    }
}
