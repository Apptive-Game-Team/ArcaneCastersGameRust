//! Port of `J/bot/service/BotGameScheduler.java`: keeps a number of bot-versus-bot practice
//! matches running while the server is otherwise idle.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ac_data::bot::bot_persona::BotPersona;
use ac_data::server::server_repository::ServerState;
use ac_protocol::common::SessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::util::random::{JavaRandom, RandomGenerator};
use tracing::{info, warn};

use crate::bot::config::bot_auto_match_properties::BotAutoMatchProperties;
use crate::session::service::session_service::SessionService;
use crate::store::GameStore;

const SESSION_PREFIX: &str = "bot-auto-";
/// Same default as `MmrService` for a bot without a `users` row.
const DEFAULT_MMR: i32 = 1000;

/// What the scheduler creates sessions through; the session service in production.
pub trait BotSessionCreator: Send + Sync {
    fn unavailable_bot_ids(&self) -> HashSet<i64> {
        HashSet::new()
    }
    fn active_sessions(&self) -> usize;
    /// `SessionService.getParticipantUserIds`.
    fn participant_user_ids(&self) -> HashSet<i64>;
    fn create_session(&self, session_dto: &SessionDto) -> Result<(), String>;
}

impl BotSessionCreator for Arc<SessionService> {
    fn unavailable_bot_ids(&self) -> HashSet<i64> {
        self.unavailable_learned_bot_ids()
    }
    fn active_sessions(&self) -> usize {
        self.get_active_sessions()
    }

    fn participant_user_ids(&self) -> HashSet<i64> {
        self.get_participant_user_ids()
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

        let mut matchable = match self.store.find_matchable_bot_personas() {
            Ok(bots) => bots,
            Err(failure) => {
                warn!("[BotGameScheduler] Can't read the bot personas: {failure}");
                return;
            }
        };
        let unavailable = self.sessions.unavailable_bot_ids();
        matchable.retain(|bot| !unavailable.contains(&bot.user_id));
        if matchable.len() < 2 {
            warn!(
                "[BotGameScheduler] Need at least two matchable bot personas. matchableCount={}",
                matchable.len()
            );
            return;
        }
        let candidate_ids: Vec<i64> = matchable.iter().map(|bot| bot.user_id).collect();
        let mmr_by_user_id = match self.store.find_mmr_by_user_ids(&candidate_ids) {
            Ok(mmr) => mmr,
            Err(failure) => {
                warn!("[BotGameScheduler] Can't read the bot mmr: {failure}");
                return;
            }
        };
        let mut busy_user_ids = self.sessions.participant_user_ids();

        // Ramp up over several sweeps instead of creating the whole shortfall in one go. Each
        // session costs a deck query, a record insert, an object graph and a thread start, all
        // synchronous on the scheduler thread.
        let sessions_this_sweep =
            missing_games.min(i64::from(self.properties.max_sessions_per_sweep));
        for _ in 0..sessions_this_sweep {
            // Free bots are preferred, but with fewer than two of them the pool is every matchable
            // bot: a server asked for more bot games than it has bot pairs must still reach its
            // target.
            let free: Vec<BotPersona> = matchable
                .iter()
                .filter(|bot| !busy_user_ids.contains(&bot.user_id))
                .cloned()
                .collect();
            let pool = if free.len() >= 2 { &free } else { &matchable };
            let (left_bot, right_bot) = {
                let mut random = self
                    .random
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                pick_pair(
                    pool,
                    &mmr_by_user_id,
                    self.properties.nearest_opponent_count,
                    &mut |bound| random.next_int_bound(bound as i32) as usize,
                )
            };
            busy_user_ids.insert(left_bot.user_id);
            busy_user_ids.insert(right_bot.user_id);
            if !self.create_bot_game(&left_bot, &right_bot) {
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
    fn create_bot_game(&self, left_bot: &BotPersona, right_bot: &BotPersona) -> bool {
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

/// Picks the first bot at random, then its opponent at random among the `nearest_count` other
/// bots closest to it in MMR. A bot without an mmr entry counts as 1000. Returns
/// `(first, opponent)`; `candidates` needs at least two bots. `random` is `nextInt(bound)`.
pub fn pick_pair(
    candidates: &[BotPersona],
    mmr_by_user_id: &HashMap<i64, i32>,
    nearest_count: i32,
    random: &mut dyn FnMut(usize) -> usize,
) -> (BotPersona, BotPersona) {
    let first = candidates[random(candidates.len())].clone();
    let first_mmr = mmr_of(&first, mmr_by_user_id);
    let mut others: Vec<&BotPersona> = candidates
        .iter()
        .filter(|bot| bot.user_id != first.user_id)
        .collect();
    others.sort_by_key(|bot| {
        (
            (i64::from(mmr_of(bot, mmr_by_user_id)) - i64::from(first_mmr)).abs(),
            bot.user_id,
        )
    });
    others.truncate(nearest_count.max(0) as usize);
    let opponent = others[random(others.len())].clone();
    (first, opponent)
}

fn mmr_of(bot: &BotPersona, mmr_by_user_id: &HashMap<i64, i32>) -> i32 {
    mmr_by_user_id
        .get(&bot.user_id)
        .copied()
        .unwrap_or(DEFAULT_MMR)
}
