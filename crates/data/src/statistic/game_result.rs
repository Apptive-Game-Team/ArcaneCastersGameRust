/// Java `SessionType`; the name is what `game_type` stores. `Playground` is not a database
/// label, so sessions of that type are never recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionType {
    Pvp,
    Practice,
    Pve,
    Playground,
}

impl SessionType {
    /// The `game_type` enum label (`PVP`, `Practice`, `PVE`) or the Java constant name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pvp => "PVP",
            Self::Practice => "Practice",
            Self::Pve => "PVE",
            Self::Playground => "Playground",
        }
    }
}

/// Stored in `statistic_games.outcome`; only WIN rows carry win and loss user ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOutcome {
    Win,
    Draw,
    Abandoned,
}

impl GameOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Win => "WIN",
            Self::Draw => "DRAW",
            Self::Abandoned => "ABANDONED",
        }
    }
}

/// Lifecycle state of a `statistic_game_sessions` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSessionStatus {
    InProgress,
    Completed,
    Draw,
    Abandoned,
}

impl GameSessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InProgress => "IN_PROGRESS",
            Self::Completed => "COMPLETED",
            Self::Draw => "DRAW",
            Self::Abandoned => "ABANDONED",
        }
    }
}

/// One row of the deck the player brought into the match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatisticDeck {
    pub magic_id: i64,
    pub user_id: i64,
    pub count: i32,
}

/// How many times a user cast a magic in the match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatisticMagic {
    pub magic_id: i64,
    pub user_id: i64,
    pub count: i32,
}

/// Java `UpdateTimeStatistic`: frame interval statistics of one game system.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateTimeStatistic {
    pub min_interval: i64,
    pub max_interval: i64,
    pub mean_interval: f32,
    pub frame_num: i32,
}

impl Default for UpdateTimeStatistic {
    fn default() -> Self {
        Self {
            min_interval: i64::MAX,
            max_interval: i64::MIN,
            mean_interval: 0.0,
            frame_num: 0,
        }
    }
}

impl UpdateTimeStatistic {
    pub fn add_interval(&mut self, interval: i64) {
        self.min_interval = self.min_interval.min(interval);
        self.max_interval = self.max_interval.max(interval);
        // float arithmetic as in Java: the long interval widens to float first.
        let total_interval = self.mean_interval * self.frame_num as f32 + interval as f32;
        self.frame_num += 1;
        self.mean_interval = total_interval / self.frame_num as f32;
    }
}

/// Java `GameResultDto`. `win_user_id` and `loss_user_id` are `None` unless the outcome is WIN.
/// `update_times` keeps the caller's order, which is the insertion order of the rows.
#[derive(Debug, Clone, PartialEq)]
pub struct GameResult {
    pub session_type: SessionType,
    pub outcome: GameOutcome,
    pub win_user_id: Option<i64>,
    pub loss_user_id: Option<i64>,
    pub duration_seconds: i64,
    /// The same length in milliseconds, for the `matchResult` line of a locally hosted server
    /// (Java's `GameResultDto.duration().toMillis()`); `statistic_games` keeps the seconds.
    pub duration_millis: i64,
    pub decks: Vec<StatisticDeck>,
    pub magics: Vec<StatisticMagic>,
    pub update_times: Vec<(String, UpdateTimeStatistic)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_mean_matches_java_float_math() {
        let mut statistic = UpdateTimeStatistic::default();
        statistic.add_interval(50_000_000);
        statistic.add_interval(70_000_000);
        assert_eq!(statistic.min_interval, 50_000_000);
        assert_eq!(statistic.max_interval, 70_000_000);
        assert_eq!(statistic.frame_num, 2);
        assert!((statistic.mean_interval - 60_000_000.0).abs() < 8.0);
    }

    #[test]
    fn labels() {
        assert_eq!(SessionType::Practice.as_str(), "Practice");
        assert_eq!(GameSessionStatus::InProgress.as_str(), "IN_PROGRESS");
        assert_eq!(GameOutcome::Abandoned.as_str(), "ABANDONED");
    }
}
