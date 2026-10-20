//! What the session code asks of the database and of the lobby, as blocking calls.
//!
//! Java's services (`UserService`, `MmrService`, `DeckService`, `StatisticService`,
//! `GameSessionRecordService`, `UserScenarioService`, `BotPersonaService`, `ServerStatusService`)
//! are called synchronously from the loop thread, the scheduler threads and the request threads.
//! The port keeps that: every method here blocks, so it is called from a session OS thread or
//! from `spawn_blocking`, never from inside the async runtime. [`PostgresGameStore`] drives
//! `ac-data` on the runtime handle it was built with; tests use an in-memory store.

pub mod postgres_game_store;

use ac_data::DataResult;
use std::collections::HashMap;

use ac_data::bot::bot_persona::{BotPersona, BotPersonaRequest};
use ac_data::bot::llm_api_key_repository::StoredLlmKey;
use ac_data::deck::deck_repository::CardsDto;
use ac_data::game::mmr_service::{RatingRef, ResultMmr, ResultType};
use ac_data::server::server_repository::ServerState;
use ac_data::statistic::game_result::{GameResult, GameSessionStatus, SessionType};

pub use postgres_game_store::{BlockingLobbyNotifier, PostgresGameStore};

pub trait GameStore: Send + Sync {
    // ---- MmrService ----

    /// `fetchRating`: the stored rating, 1000 when there is none.
    fn fetch_rating(&self, participant_id: i64) -> DataResult<i16>;

    /// `updateMatchResult`, one transaction.
    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        outcome_left: ResultType,
        rate_humans_against_bots: bool,
    ) -> DataResult<ResultMmr>;

    /// `resolveRatingRef`: the stored rating (1000 when there is none) with where it is stored.
    fn resolve_rating_ref(&self, participant_id: i64) -> DataResult<RatingRef>;

    /// `saveMatchResult`, one transaction: stores a result computed from these two references.
    fn save_match_result(
        &self,
        left: RatingRef,
        right: RatingRef,
        new_left: i16,
        new_right: i16,
    ) -> DataResult<()>;

    // ---- UserService ----

    /// Bots are skipped by the implementation.
    fn mark_online(&self, user_id: i64) -> DataResult<()>;
    fn increment_total_wins(&self, user_id: i64) -> DataResult<()>;
    /// 0.5 to 1.0; bots and unknown users answer 1.0.
    fn novice_progress(&self, user_id: i64) -> DataResult<f64>;
    fn advance_novice_progress(&self, user_id: i64) -> DataResult<()>;

    // ---- DeckRepository ----

    /// The selected deck of a participant, one row per magic with its count.
    fn get_selected_deck(&self, user_id: i64) -> DataResult<Vec<CardsDto>>;
    /// The distinct magics among `magic_ids`, each with count 1.
    fn get_magics(&self, magic_ids: &[i64]) -> DataResult<Vec<CardsDto>>;

    // ---- StatisticRepository ----

    /// The whole result in one transaction; returns the `statistic_games.id`.
    fn save_game_result(&self, result: &GameResult) -> DataResult<i64>;

    // ---- GameSessionRecordService (never fails: errors are logged by the implementation) ----

    fn record_start(
        &self,
        session_id: &str,
        left_user_id: i64,
        right_user_id: i64,
        session_type: SessionType,
    );
    fn record_end(
        &self,
        session_id: &str,
        status: GameSessionStatus,
        end_reason: Option<&str>,
        end_detail: Option<&str>,
        statistic_game_id: Option<i64>,
    );
    fn abandon_leftover_sessions(&self);

    // ---- UserScenarioService ----

    /// `markFinished`: bots and sessions without a scenario are skipped.
    fn mark_scenario_finished(&self, user_id: i64, scenario_id: Option<i64>) -> DataResult<()>;

    // ---- BotPersonaService ----

    fn find_all_bot_personas(&self) -> DataResult<Vec<BotPersona>>;
    /// Enabled, not hospitality, and either the rule brain or an LLM brain whose provider key is
    /// not currently unavailable (`findMatchable`).
    fn find_matchable_bot_personas(&self) -> DataResult<Vec<BotPersona>>;
    /// Mmr per user id for the ids that have a `users` row; the others are left out.
    fn find_mmr_by_user_ids(&self, user_ids: &[i64]) -> DataResult<HashMap<i64, i32>>;
    fn find_bot_persona(&self, user_id: i64) -> DataResult<Option<BotPersona>>;
    /// `findByParticipantIdOrDefault`.
    fn find_bot_persona_or_default(&self, participant_id: i64) -> DataResult<BotPersona>;
    fn create_bot_persona(&self, request: &BotPersonaRequest) -> DataResult<BotPersona>;
    fn update_bot_persona(
        &self,
        user_id: i64,
        request: &BotPersonaRequest,
    ) -> DataResult<BotPersona>;
    fn delete_bot_persona(&self, user_id: i64) -> DataResult<()>;

    // ---- LlmApiKeyRepository ----

    fn find_llm_stored_key(&self, provider: &str) -> DataResult<Option<StoredLlmKey>>;
    /// Marks the provider's key unavailable for `minutes` from now; returns the rows changed.
    fn mark_llm_key_unavailable(
        &self,
        provider: &str,
        minutes: i64,
        reason: &str,
    ) -> DataResult<u64>;

    // ---- ServerStatusService ----

    fn current_server_state(&self) -> ServerState;
    fn set_server_status(&self, state: ServerState) -> DataResult<()>;
    fn publish_heartbeat(&self, session_count: i32) -> DataResult<()>;
    fn find_target_bot_sessions(&self) -> DataResult<Option<i32>>;

    // ---- health ----

    /// The datasource check of `/actuator/health`.
    fn is_database_up(&self) -> bool;
}

/// `LobbySessionClient.notifySessionEnded`, blocking. Never fails: the lobby reconciler is the
/// safety net.
pub trait LobbyNotifier: Send + Sync {
    fn notify_session_ended(&self, session_id: &str);
}
