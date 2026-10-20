//! Port of `J/local/LocalStatisticService.java`.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use ac_data::DataResult;
use ac_data::statistic::game_result::{GameOutcome, GameResult};
use tracing::info;

use super::local_match_result::{Entry, LocalMatchResult};
use super::local_match_stats::LocalMatchStats;
use super::local_protocol::LocalProtocol;
use crate::session::service::session_service::SessionEntry;
use crate::statistic::service::statistic_service::GameResultSink;

/// Statistics for a locally hosted server. The result is built exactly as on a shared server,
/// from the same `GameResultBuilder`, but instead of being written to `statistic_games` it is
/// printed as `matchStats` and `matchResult` lines; the client reports it to the lobby. Nothing
/// is written to the database.
pub struct LocalStatisticService {
    protocol: Arc<LocalProtocol>,
    server_version: String,
    // Sessions ended from outside the match (a newer local session or a shutdown request). Their
    // result is ABANDONED unless the board already had a winner when the loop stopped.
    abandoned_sessions: Mutex<HashSet<String>>,
    // Matches whose result lines are not written yet; removed only after both lines are out.
    unreported_sessions: Mutex<HashSet<String>>,
}

fn lock(set: &Mutex<HashSet<String>>) -> MutexGuard<'_, HashSet<String>> {
    set.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl LocalStatisticService {
    pub fn new(protocol: Arc<LocalProtocol>, server_version: String) -> Self {
        Self {
            protocol,
            server_version,
            abandoned_sessions: Mutex::new(HashSet::new()),
            unreported_sessions: Mutex::new(HashSet::new()),
        }
    }

    /// The session's result lines are still to come (`createBuilder`).
    pub fn expect_result(&self, session_id: &str) {
        lock(&self.unreported_sessions).insert(session_id.to_string());
    }

    /// The session was never created, so no result is coming.
    pub fn forget(&self, session_id: &str) {
        lock(&self.unreported_sessions).remove(session_id);
    }

    /// Whether this match still has to write its `matchStats` and `matchResult` lines.
    pub fn has_unreported_result(&self, session_id: &str) -> bool {
        lock(&self.unreported_sessions).contains(session_id)
    }

    /// Makes the coming end of this match report ABANDONED; call before closing its loop.
    pub fn mark_abandoned(&self, session_id: &str) {
        lock(&self.abandoned_sessions).insert(session_id.to_string());
    }

    fn report(&self, entry: &SessionEntry, result: &GameResult) {
        let session_id = entry.session_object.get_session_id().to_string();
        let tick_rate = entry.tick_rate;
        let (mean_fps, p10_fps) = entry.statistics.frame_rates().unwrap_or((0.0, 0.0));
        // Java's GameContext.getFrameNum, which the loop publishes on its handle every frame.
        let frame_count = entry.handle.get_frame_num();

        self.protocol.match_stats(&LocalMatchStats::new(
            session_id.clone(),
            tick_rate,
            round(mean_fps),
            round(p10_fps),
        ));
        self.protocol.match_result(&LocalMatchResult {
            message_type: LocalMatchResult::TYPE,
            session_id: session_id.clone(),
            outcome: result.outcome.as_str(),
            win_user_id: result.win_user_id,
            loss_user_id: result.loss_user_id,
            duration_millis: result.duration_millis,
            frame_count,
            tick_rate,
            local_server_version: self.server_version.clone(),
            decks: result
                .decks
                .iter()
                .map(|deck| Entry {
                    user_id: deck.user_id,
                    magic_id: deck.magic_id,
                    count: deck.count,
                })
                .collect(),
            magics: result
                .magics
                .iter()
                .map(|magic| Entry {
                    user_id: magic.user_id,
                    magic_id: magic.magic_id,
                    count: magic.count,
                })
                .collect(),
        });
        lock(&self.unreported_sessions).remove(&session_id);
        info!(
            "[Local] Match reported; sessionId: {}, outcome: {}, meanFps: {}, p10Fps: {}",
            session_id,
            result.outcome.as_str(),
            mean_fps,
            p10_fps
        );
    }
}

impl GameResultSink for LocalStatisticService {
    fn records_frame_rates(&self) -> bool {
        true
    }

    /// Java decides "ABANDONED" when it marks the session, from whether the result checker had
    /// already decided the match. The checker lives on the loop thread here, so the decision is
    /// made from the result instead: a match that ended with a winner keeps its WIN, anything
    /// else cut off from outside is ABANDONED.
    fn save(&self, entry: &SessionEntry, result: &GameResult) -> DataResult<Option<i64>> {
        let abandoned =
            lock(&self.abandoned_sessions).remove(entry.session_object.get_session_id());
        if abandoned && result.outcome != GameOutcome::Win {
            let abandoned_result = GameResult {
                outcome: GameOutcome::Abandoned,
                win_user_id: None,
                loss_user_id: None,
                ..result.clone()
            };
            self.report(entry, &abandoned_result);
        } else {
            self.report(entry, result);
        }
        Ok(None)
    }
}

fn round(fps: f64) -> f64 {
    // Java's Math.round(fps * 10) / 10.0; Math.round is floor(x + 0.5).
    (fps * 10.0 + 0.5).floor() / 10.0
}
