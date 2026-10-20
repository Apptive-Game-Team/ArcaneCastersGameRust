//! Port of `J/statistic/service/StatisticService.java`.
//!
//! Java keeps one builder per `GameContext` in a map. The context cannot leave its loop thread
//! here, so each session owns a [`StatisticRecorder`] instead: the loop thread records casts and
//! timings into it, and whoever ends the session (the loop's own teardown or the watchdog) takes
//! the builder out exactly once, as Java's `gameResultBuilderMap.remove` does.

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Instant;

use ac_data::DataResult;
use ac_data::statistic::game_result::SessionType as RecordedSessionType;
use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::dto::Master;

use crate::deck::service::deck_service::DeckService;
use crate::statistic::domain::game_result_builder::GameResultBuilder;
use crate::store::GameStore;

/// The builder of one session, or nothing for a session that is not recorded (debug sessions)
/// or whose result was already saved.
#[derive(Debug, Default)]
pub struct StatisticRecorder {
    builder: Mutex<Option<GameResultBuilder>>,
}

impl StatisticRecorder {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn lock(&self) -> MutexGuard<'_, Option<GameResultBuilder>> {
        self.builder
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn set_builder(&self, builder: GameResultBuilder) {
        *self.lock() = Some(builder);
    }

    pub fn has_builder(&self) -> bool {
        self.lock().is_some()
    }

    /// `saveMagic`.
    pub fn record_magic(&self, user_id: i64, magic_id: i64) {
        if let Some(builder) = self.lock().as_mut() {
            builder.record_magic(user_id, magic_id);
        }
    }

    /// `saveUpdateTime`. The name stays the simple class name of the system, so rows already
    /// recorded for each system keep the exact same value in the name column.
    pub fn add_interval(&self, name: &str, interval_nanos: i64) {
        if let Some(builder) = self.lock().as_mut() {
            builder.add_interval(name, interval_nanos);
        }
    }

    /// `saveFrameStart`.
    pub fn record_frame_start(&self, now: Instant) {
        if let Some(builder) = self.lock().as_mut() {
            builder.record_frame_start(now);
        }
    }

    fn take(&self) -> Option<GameResultBuilder> {
        self.lock().take()
    }

    /// A copy of the builder, for tests and diagnostics.
    pub fn snapshot(&self) -> Option<GameResultBuilder> {
        self.lock().clone()
    }
}

/// The `game_type` a session is recorded under; `Playground` is never recorded.
pub fn recorded_session_type(session_type: SessionType) -> RecordedSessionType {
    match session_type {
        SessionType::PVP => RecordedSessionType::Pvp,
        SessionType::Practice => RecordedSessionType::Practice,
        SessionType::PVE => RecordedSessionType::Pve,
        SessionType::Playground => RecordedSessionType::Playground,
    }
}

#[derive(Clone)]
pub struct StatisticService {
    store: Arc<dyn GameStore>,
    deck_service: DeckService,
}

impl StatisticService {
    pub fn new(store: Arc<dyn GameStore>) -> Self {
        Self {
            deck_service: DeckService::new(store.clone()),
            store,
        }
    }

    /// `createBuilder`: both decks as the session dealt them, not the selected decks read back
    /// out of the database - a session started from a matchmaking snapshot can differ from what
    /// the user has selected by the time the match ends.
    pub fn create_builder(&self, session_object: &SessionObject) -> DataResult<GameResultBuilder> {
        let left_user_id = session_object.get_left_user_id();
        let right_user_id = session_object.get_right_user_id();
        let mut builder = GameResultBuilder::new(left_user_id, right_user_id);
        // Session creation waits for this; the two reads are independent, so they share one
        // database round trip instead of taking two.
        let left_deck_card_ids = session_object.get_left_deck_card_ids();
        let right_deck_card_ids = session_object.get_right_deck_card_ids();
        let deck_service = &self.deck_service;
        let (left_cards, right_cards) = thread::scope(|scope| {
            let right =
                scope.spawn(move || deck_service.get_cards_by_magic_ids(&right_deck_card_ids));
            let left = deck_service.get_cards_by_magic_ids(&left_deck_card_ids);
            let right = right
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            (left, right)
        });
        builder.record_deck(left_user_id, &left_cards?);
        builder.record_deck(right_user_id, &right_cards?);
        Ok(builder)
    }

    /// `saveGameResult`: the `statistic_games` id, or `None` when this session never had a
    /// builder (debug sessions).
    pub fn save_game_result(
        &self,
        recorder: &StatisticRecorder,
        loser: Option<Master>,
        session_type: SessionType,
    ) -> DataResult<Option<i64>> {
        let Some(builder) = recorder.take() else {
            return Ok(None);
        };
        let result = builder.build(loser, recorded_session_type(session_type));
        self.store.save_game_result(&result).map(Some)
    }

    /// `saveAbandonedGameResult`: flushes whatever the builder accumulated up to the stall,
    /// including the age of the frame that never finished.
    pub fn save_abandoned_game_result(
        &self,
        recorder: &StatisticRecorder,
        session_type: SessionType,
    ) -> DataResult<Option<i64>> {
        let Some(mut builder) = recorder.take() else {
            return Ok(None);
        };
        let result = builder.build_abandoned(recorded_session_type(session_type), Instant::now());
        self.store.save_game_result(&result).map(Some)
    }
}
