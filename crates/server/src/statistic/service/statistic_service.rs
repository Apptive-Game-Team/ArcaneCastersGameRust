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
use ac_data::statistic::game_result::{GameResult, SessionType as RecordedSessionType};
use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::dto::Master;

use crate::deck::service::deck_service::DeckService;
use crate::local::frame_rate_recorder::FrameRateRecorder;
use crate::session::service::session_service::SessionEntry;
use crate::statistic::domain::game_result_builder::GameResultBuilder;
use crate::store::GameStore;

/// The builder of one session, or nothing for a session that is not recorded (debug sessions)
/// or whose result was already saved.
#[derive(Debug, Default)]
pub struct StatisticRecorder {
    builder: Mutex<Option<GameResultBuilder>>,
    // Every frame interval, kept only where the result reports a percentile frame rate (a
    // locally hosted server, Java's `LocalStatisticService.frameRecorders`).
    frame_rates: Option<Mutex<FrameRateRecorder>>,
}

impl StatisticRecorder {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// A recorder that also keeps every frame interval for [`frame_rates`](Self::frame_rates).
    pub fn recording_frame_rates() -> Arc<Self> {
        Arc::new(Self {
            frame_rates: Some(Mutex::new(FrameRateRecorder::new())),
            ..Self::default()
        })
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

    /// 연결과 로딩에 쓴 시간을 경기 시간과 보상 판정에 포함하지 않는다.
    pub fn begin_play(&self) {
        if let Some(builder) = self.lock().as_mut() {
            builder.begin_play(Instant::now());
        }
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
        if let Some(frame_rates) = &self.frame_rates {
            frame_rates
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .record_frame_start(now);
        }
    }

    /// The mean and the 10th percentile frame rate so far; `None` when this recorder does not
    /// keep frame intervals.
    pub fn frame_rates(&self) -> Option<(f64, f64)> {
        self.frame_rates.as_ref().map(|frame_rates| {
            let frame_rates = frame_rates
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (frame_rates.mean_fps(), frame_rates.p10_fps())
        })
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

/// Where a finished match's result goes. A shared server writes it to `statistic_games`
/// through the store; a locally hosted server prints it for its client instead (Java's
/// `LocalStatisticService` overrides `saveGameResult`).
pub trait GameResultSink: Send + Sync {
    /// Whether each session keeps every frame interval ([`StatisticRecorder::frame_rates`]).
    fn records_frame_rates(&self) -> bool {
        false
    }

    /// The `statistic_games` id, when the result was written there.
    fn save(&self, entry: &SessionEntry, result: &GameResult) -> DataResult<Option<i64>>;
}

/// `StatisticRepository.saveGameResult`.
struct StoreGameResultSink(Arc<dyn GameStore>);

impl GameResultSink for StoreGameResultSink {
    fn save(&self, _entry: &SessionEntry, result: &GameResult) -> DataResult<Option<i64>> {
        self.0.save_game_result(result).map(Some)
    }
}

#[derive(Clone)]
pub struct StatisticService {
    deck_service: DeckService,
    sink: Arc<dyn GameResultSink>,
}

impl StatisticService {
    pub fn new(store: Arc<dyn GameStore>) -> Self {
        Self {
            deck_service: DeckService::new(store.clone()),
            sink: Arc::new(StoreGameResultSink(store)),
        }
    }

    /// Results go to `sink` instead of the store.
    pub fn with_sink(store: Arc<dyn GameStore>, sink: Arc<dyn GameResultSink>) -> Self {
        Self {
            deck_service: DeckService::new(store),
            sink,
        }
    }

    /// The recorder of a new session.
    pub fn new_recorder(&self) -> Arc<StatisticRecorder> {
        if self.sink.records_frame_rates() {
            StatisticRecorder::recording_frame_rates()
        } else {
            StatisticRecorder::new()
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
        entry: &SessionEntry,
        loser: Option<Master>,
        session_type: SessionType,
    ) -> DataResult<Option<i64>> {
        let Some(builder) = entry.statistics.take() else {
            return Ok(None);
        };
        let result = builder.build(loser, recorded_session_type(session_type));
        self.sink.save(entry, &result)
    }

    /// `saveAbandonedGameResult`: flushes whatever the builder accumulated up to the stall,
    /// including the age of the frame that never finished.
    pub fn save_abandoned_game_result(
        &self,
        entry: &SessionEntry,
        session_type: SessionType,
    ) -> DataResult<Option<i64>> {
        let Some(mut builder) = entry.statistics.take() else {
            return Ok(None);
        };
        let result = builder.build_abandoned(recorded_session_type(session_type), Instant::now());
        self.sink.save(entry, &result)
    }
}
