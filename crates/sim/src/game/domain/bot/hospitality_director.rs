//! Port of `J/game/domain/bot/HospitalityDirector.java`.

/// Summon whatever the player's board answers best.
pub const FULL: f64 = -1.0;

/// Still deliberately weak, but not a gift; used once the player is clearly ahead.
pub const EASED: f64 = -0.2;

/// Between the two, for a board that is close.
pub const PARTIAL: f64 = -0.6;

/// Unit lead at which the player is treated as clearly ahead on board.
pub const COMFORTABLE_LEAD: i32 = 2;

/// Defensive pressure at which the player is treated as clearly ahead regardless of counts.
pub const COMFORTABLE_PRESSURE: f64 = 0.6;

/// Used when the player's progress is unknown; the value a first-time player starts at.
pub const DEFAULT_BOARD_SHARE: f64 = 0.5;

/// How hard the hospitality bot leans into losing, one cast at a time.
///
/// The bot this drives is the opponent a new player meets at the end of the tutorial. It is meant
/// to lose, but never to look like it is being polite about it. Difficulty comes from what it
/// summons - a unit the player's board beats - and never from summoning less often. Standing
/// still is the one failure mode that reads as being humoured, and it costs more than losing the
/// fight would, which is why `CastDeadline` caps how long the bot may stay quiet rather than how
/// often it may act.
///
/// The dial it turns is `counterAggression`, whose negative half makes the brain prefer the play
/// the enemy board answers best. Full hospitality is a unit that walks straight into what the
/// player already has out; eased hospitality is a unit that is merely unremarkable, so a player
/// who is already ahead still has something to beat.
#[derive(Debug, Clone, Copy)]
pub struct HospitalityDirector {
    /// The share of the player's board the bot is allowed to match.
    ///
    /// This is the player's own novice progress. Merely staying under them is not enough -
    /// spending down to the last point of that leaves the bot permanently a hair behind, which
    /// plays as a tight rival rather than an opponent going down. Starting at half, the fight is
    /// visibly theirs; as they win it climbs, and at 1.0 the bot holds nothing back, which is the
    /// same thing as their having left the tutorial.
    board_share: f64,
}

impl HospitalityDirector {
    pub fn new(board_share: f64) -> Self {
        Self {
            board_share: board_share.clamp(DEFAULT_BOARD_SHARE, 1.0),
        }
    }

    /// Mana the bot may still commit before its board stops being comfortably weaker than the
    /// player's. Zero or less means it should not summon at all right now.
    ///
    /// `enemy_board_mana` is what the player has standing, priced by mana spent and health left;
    /// `own_board_mana` is the same for the bot.
    pub fn summon_allowance(&self, enemy_board_mana: i32, own_board_mana: i32) -> i32 {
        (enemy_board_mana as f64 * self.board_share) as i32 - own_board_mana
    }

    /// `player_unit_count` and `bot_unit_count` are the bodies each side has on the field;
    /// `pressure` is how hard the player is pushing, 0 to 1, from `ThreatAssessment`.
    pub fn aggression(&self, player_unit_count: i32, bot_unit_count: i32, pressure: f64) -> f64 {
        let lead = player_unit_count - bot_unit_count;

        // The player is not ahead on board. Hand the fight over: summon the thing their units
        // answer best, so the next trade goes their way.
        if lead <= 0 {
            return FULL;
        }

        // The player is winning on their own. Easing off here is what keeps the win worth having
        // - a bot that only ever feeds is not an opponent.
        if lead >= COMFORTABLE_LEAD || pressure >= COMFORTABLE_PRESSURE {
            return EASED;
        }

        PARTIAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 진행도 0.7인 플레이어를 상대하는 봇.
    fn director() -> HospitalityDirector {
        HospitalityDirector::new(0.7)
    }

    // 플레이어 보드의 일정 비율까지만 쓴다. 한도를 끝까지 채우면 늘 아슬아슬하게만 약한
    // 상대가 되어, 접대가 아니라 빡빡한 라이벌이 된다.
    #[test]
    fn leaves_the_bot_well_under_the_players_board() {
        assert_eq!(director().summon_allowance(100, 0), 70);
    }

    // 비율은 플레이어의 진행도 그 자체다. 갓 시작한 사람에게는 절반만 맞선다.
    #[test]
    fn holds_back_further_against_a_player_who_has_just_started() {
        assert_eq!(HospitalityDirector::new(0.5).summon_allowance(100, 0), 50);
    }

    // 1.0은 더 이상 봐주지 않는다는 뜻이고, 그건 곧 튜토리얼을 벗어났다는 뜻이다.
    #[test]
    fn holds_nothing_back_at_full_progress() {
        assert_eq!(HospitalityDirector::new(1.0).summon_allowance(100, 0), 100);
    }

    // 범위 밖 값이 들어와도 시작값보다 더 봐주거나 전력보다 세게 나가지 않는다.
    #[test]
    fn clamps_progress_to_the_tutorial_range() {
        assert_eq!(HospitalityDirector::new(0.0).summon_allowance(100, 0), 50);
        assert_eq!(HospitalityDirector::new(5.0).summon_allowance(100, 0), 100);
    }

    #[test]
    fn counts_what_the_bot_already_has_out_against_its_allowance() {
        assert_eq!(director().summon_allowance(100, 50), 20);
    }

    // 이미 비율을 넘겨 두었으면 더 낼 것이 없다.
    #[test]
    fn allows_nothing_once_the_bot_has_spent_its_share() {
        assert!(director().summon_allowance(100, 70) <= 0);
    }

    #[test]
    fn allows_nothing_against_an_empty_board() {
        assert!(director().summon_allowance(0, 0) <= 0);
    }

    #[test]
    fn hands_the_fight_over_when_the_player_is_not_ahead_on_board() {
        assert_eq!(director().aggression(0, 0, 0.0), FULL);
        assert_eq!(director().aggression(1, 3, 0.0), FULL);
    }

    #[test]
    fn eases_off_once_the_player_is_clearly_ahead() {
        assert_eq!(director().aggression(3, 1, 0.0), EASED);
    }

    // Unit counts miss a player who is winning with one strong body rather than several.
    #[test]
    fn eases_off_when_the_player_is_pushing_hard_regardless_of_counts() {
        assert_eq!(director().aggression(1, 0, 0.9), EASED);
    }

    #[test]
    fn stays_between_the_two_on_a_close_board() {
        assert_eq!(director().aggression(1, 0, 0.0), PARTIAL);
    }

    // The whole range is negative on purpose. A non-negative value would make the tutorial
    // opponent start playing to win, which is the one thing it must never do.
    #[test]
    fn never_asks_for_a_play_that_beats_the_player() {
        for player_units in 0..=5 {
            for bot_units in 0..=5 {
                let mut pressure = 0.0;
                while pressure <= 1.0 {
                    let aggression = director().aggression(player_units, bot_units, pressure);
                    assert!(aggression < 0.0);
                    assert!(aggression >= FULL);
                    pressure += 0.25;
                }
            }
        }
    }
}
