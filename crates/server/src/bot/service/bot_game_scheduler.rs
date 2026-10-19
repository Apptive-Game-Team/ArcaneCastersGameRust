//! Port of `J/bot/service/BotGameScheduler.java`: keeps a number of bot-versus-bot practice
//! matches running while the server is otherwise idle.

use std::sync::{Arc, Mutex};

use ac_data::bot::bot_persona::BotPersona;
use ac_data::server::server_repository::ServerState;
use ac_protocol::common::SessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::util::collections::shuffle;
use ac_sim::game::util::random::JavaRandom;
use tracing::{info, warn};

use crate::bot::config::bot_auto_match_properties::BotAutoMatchProperties;
use crate::session::service::session_service::SessionService;
use crate::store::GameStore;

const SESSION_PREFIX: &str = "bot-auto-";

/// What the scheduler creates sessions through; the session service in production.
pub trait BotSessionCreator: Send + Sync {
    fn active_sessions(&self) -> usize;
    fn create_session(&self, session_dto: &SessionDto) -> Result<(), String>;
}

impl BotSessionCreator for Arc<SessionService> {
    fn active_sessions(&self) -> usize {
        self.get_active_sessions()
    }

    fn create_session(&self, session_dto: &SessionDto) -> Result<(), String> {
        SessionService::create_session(self, session_dto)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

pub struct BotGameScheduler {
    sessions: Arc<dyn BotSessionCreator>,
    store: Arc<dyn GameStore>,
    properties: BotAutoMatchProperties,
    /// `server.max-sessions`, the capacity this server publishes.
    max_sessions: Option<i32>,
    random: Mutex<JavaRandom>,
}

impl BotGameScheduler {
    pub fn new(
        sessions: Arc<dyn BotSessionCreator>,
        store: Arc<dyn GameStore>,
        properties: BotAutoMatchProperties,
        max_sessions: Option<i32>,
    ) -> Self {
        Self {
            sessions,
            store,
            properties,
            max_sessions,
            random: Mutex::new(JavaRandom::from_entropy()),
        }
    }

    /// One sweep; scheduled every `bot.auto-match.check-interval-ms`.
    pub fn ensure_bot_game_when_idle(&self) {
        if !self.properties.enabled || self.store.current_server_state() != ServerState::Active {
            return;
        }

        let active_sessions = self.sessions.active_sessions() as i64;
        let capacity = self.capacity();
        if active_sessions >= capacity {
            // Nothing this sweep can do, so it does not pay for the target override read.
            return;
        }

        let missing_games =
            i64::from(self.resolve_target_sessions()).min(capacity) - active_sessions;
        if missing_games <= 0 {
            return;
        }

        let bots = match self.store.find_enabled_bot_personas() {
            Ok(bots) => bots,
            Err(failure) => {
                warn!("[BotGameScheduler] Can't read the bot personas: {failure}");
                return;
            }
        };
        if bots.len() < 2 {
            warn!(
                "[BotGameScheduler] Need at least two enabled bot personas. enabledCount={}",
                bots.len()
            );
            return;
        }

        // Ramp up over several sweeps instead of creating the whole shortfall in one go. Each
        // session costs a deck query, a record insert, an object graph and a thread start, all
        // synchronous on the scheduler thread.
        let sessions_this_sweep =
            missing_games.min(i64::from(self.properties.max_sessions_per_sweep));
        for _ in 0..sessions_this_sweep {
            if !self.create_bot_game(&bots) {
                return;
            }
        }
    }

    /// The capacity this server publishes to the `servers` table. The admin's target override is
    /// clamped to it, because a box measured to hold about a hundred sessions will still obey a
    /// target of two hundred and fall over. A missing value means no clamp.
    fn capacity(&self) -> i64 {
        self.max_sessions.map_or(i64::from(i32::MAX), i64::from)
    }

    /// The admin's per-server override on the `servers` row wins over the static
    /// `bot.auto-match.target-games` default. A failing database read must not kill the
    /// scheduler, so that also falls back to the configured default.
    fn resolve_target_sessions(&self) -> i32 {
        match self.store.find_target_bot_sessions() {
            Ok(target) => target.unwrap_or(self.properties.target_games),
            Err(failure) => {
                warn!(
                    "[BotGameScheduler] Can't read the target bot session override, using the configured default {}: {}",
                    self.properties.target_games, failure
                );
                self.properties.target_games
            }
        }
    }

    /// False when the session could not be created; Java's exception ends the sweep there.
    fn create_bot_game(&self, bots: &[BotPersona]) -> bool {
        let mut shuffled_bots = bots.to_vec();
        {
            let mut random = self
                .random
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            shuffle(&mut shuffled_bots, &mut *random);
        }

        let left_bot = &shuffled_bots[0];
        let right_bot = &shuffled_bots[1];
        let session_dto = SessionDto {
            session_id: Some(format!("{SESSION_PREFIX}{}", uuid::Uuid::new_v4())),
            uid1: Some(left_bot.user_id),
            uid2: Some(right_bot.user_id),
            session_type: Some(SessionType::Practice),
            scenario_id: None,
            left_deck_card_ids: None,
            right_deck_card_ids: None,
            tick_rate: None,
        };

        // Java lets the exception out of the sweep; Spring logs it and runs the next sweep.
        if let Err(failure) = self.sessions.create_session(&session_dto) {
            warn!("[BotGameScheduler] Failed to create an auto bot game: {failure}");
            return false;
        }
        info!(
            "[BotGameScheduler] Auto bot game created. sessionId={}, leftBot={}, rightBot={}",
            session_dto.session_id.as_deref().unwrap_or_default(),
            left_bot.name,
            right_bot.name
        );
        true
    }
}
