//! Port of `J/game/domain/bot/CastDeadline.java`.

use std::sync::atomic::{AtomicI64, Ordering};

use crate::game::domain::bot::bot_persona::BotTier;

/// How long the hospitality bot may stay silent before it has to act.
pub const HOSPITALITY_MAX_SILENCE_MILLIS: i64 = 60_000;

/// The longest the hospitality bot may go without casting.
///
/// A ceiling on silence, not a floor on frequency. The tutorial opponent is kept weak by what it
/// is allowed to summon - never anything that would put its board ahead of the player's - so it
/// does not also need to be slowed down. What it must not do is go quiet: a still opponent reads
/// as one going easy on the player, and that costs more than losing the fight does.
///
/// Every other tier has no deadline. They are already trying to win, so they never fall silent
/// for a reason the player would misread.
#[derive(Debug)]
pub struct CastDeadline {
    /// Zero means the persona has no deadline at all.
    max_silence_millis: i64,

    // Written by the bot executor thread when a cast goes out, read by the loop thread when it
    // decides whether the bot is overdue. Only one tick runs at a time, so a plain atomic is
    // enough.
    last_cast_at_millis: AtomicI64,
}

impl CastDeadline {
    pub fn for_tier(tier: BotTier, started_at_millis: i64) -> Self {
        Self {
            max_silence_millis: if tier == BotTier::Hospitality {
                HOSPITALITY_MAX_SILENCE_MILLIS
            } else {
                0
            },
            last_cast_at_millis: AtomicI64::new(started_at_millis),
        }
    }

    /// Whether the bot has been quiet long enough that it must act now.
    pub fn overdue(&self, now_millis: i64) -> bool {
        self.max_silence_millis != 0
            && now_millis - self.last_cast_at_millis.load(Ordering::Acquire)
                >= self.max_silence_millis
    }

    pub fn record_cast(&self, now_millis: i64) {
        self.last_cast_at_millis
            .store(now_millis, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_000_000;

    // A ceiling on silence, not a floor on frequency. The bot is kept weak by what it may
    // summon, not by how often, so a cast may follow the one before it immediately.
    #[test]
    fn never_stands_between_two_casts() {
        let deadline = CastDeadline::for_tier(BotTier::Hospitality, START);
        deadline.record_cast(START);

        assert!(!deadline.overdue(START + 1));
    }

    #[test]
    fn forces_the_hospitality_bot_to_act_once_it_has_been_quiet_too_long() {
        let deadline = CastDeadline::for_tier(BotTier::Hospitality, START);

        assert!(!deadline.overdue(START + HOSPITALITY_MAX_SILENCE_MILLIS - 1));
        assert!(deadline.overdue(START + HOSPITALITY_MAX_SILENCE_MILLIS));
    }

    // The clock starts at session start, not at the first cast: an opening that goes quiet reads
    // exactly the same as a mid-game one.
    #[test]
    fn counts_the_silence_before_the_first_cast_too() {
        let deadline = CastDeadline::for_tier(BotTier::Hospitality, START);

        assert!(deadline.overdue(START + HOSPITALITY_MAX_SILENCE_MILLIS));
    }

    #[test]
    fn casting_resets_the_deadline() {
        let deadline = CastDeadline::for_tier(BotTier::Hospitality, START);
        let overdue_at = START + HOSPITALITY_MAX_SILENCE_MILLIS;
        deadline.record_cast(overdue_at);

        assert!(!deadline.overdue(overdue_at));
    }

    #[test]
    fn leaves_every_other_tier_without_a_deadline() {
        for tier in BotTier::ALL {
            if tier == BotTier::Hospitality {
                continue;
            }
            let deadline = CastDeadline::for_tier(tier, START);

            assert!(
                !deadline.overdue(START + 10 * HOSPITALITY_MAX_SILENCE_MILLIS),
                "tier {tier:?}"
            );
        }
    }
}
