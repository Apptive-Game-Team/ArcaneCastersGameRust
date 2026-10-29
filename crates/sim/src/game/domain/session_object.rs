//! Port of `J/game/domain/SessionObject.java`, the parts the simulation needs.
//!
//! The session object is shared between the loop thread, the STOMP inbound threads (input,
//! emotes, pings), the debug endpoints and the bot executor, so it is `Send + Sync` and kept as
//! `Arc<SessionObject>`. Java's `SimpMessagingTemplate` becomes a [`FrameSink`] and its
//! `SpectatorSubscriptionRegistry` a [`SpectatorSubscriptionRegistry`]; the server crate
//! implements both. Java's `getGameContext()` cannot cross threads here (the context is `!Send`),
//! so other threads reach the game through [`submit_action`](SessionObject::submit_action) and
//! the loop's [`GameLoopHandle`].

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tracing::{trace, warn};

use super::bot::bot_persona::BotPersona;
use super::map::game_map::GameMap;
use super::session_type::SessionType;
use crate::game::dto::Master;
use crate::game::dto::frame_message::FrameMessage;
use crate::game::dto::ping_checker::{PingChecker, PingEvent};
use crate::game::service::card_deck::CardDeck;
use crate::game::service::game_action_queue::GameActionSender;
use crate::game::service::game_context::GameContext;
use crate::game::service::game_loop::GameLoopHandle;
use crate::game::service::mmr_service::RatingRef;
use crate::game::service::word_online_loop::WordOnlineLoop;
use crate::game::util::deck_seed_deriver;
use crate::game::util::random::{JavaRandom, RandomGenerator};

/// `SimpMessagingTemplate.convertAndSend(destination, payload)`. The server serializes the
/// payload to JSON and publishes it to the STOMP broker. Called from the loop thread for frames
/// and results, and from inbound and bot threads for emotes and bot thoughts.
pub trait FrameSink: Send + Sync {
    fn convert_and_send(&self, destination: &str, message: FrameMessage<'_>);
}

/// `SpectatorSubscriptionRegistry.hasSubscribers(destination)`: whether anyone listens on the
/// spectator destination. Counted for the whole server, so one registry serves every session.
pub trait SpectatorSubscriptionRegistry: Send + Sync {
    fn has_subscribers(&self, destination: &str) -> bool;
}

/// What a session is created with. Java spreads it over three constructors; the defaults here are
/// those of the shortest one (PVP, grassland, no scenario, a random seed).
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub session_id: String,
    pub left_user_id: i64,
    pub right_user_id: i64,
    pub left_user_cards: Vec<i64>,
    pub right_user_cards: Vec<i64>,
    pub session_type: SessionType,
    pub scenario_id: Option<i64>,
    pub map: GameMap,
    /// `ThreadLocalRandom.current().nextLong()` when `None`.
    pub random_seed: Option<i64>,
}

impl SessionConfig {
    pub fn new(session_id: impl Into<String>, left_user_id: i64, right_user_id: i64) -> Self {
        Self {
            session_id: session_id.into(),
            left_user_id,
            right_user_id,
            left_user_cards: Vec::new(),
            right_user_cards: Vec::new(),
            session_type: SessionType::PVP,
            scenario_id: None,
            map: GameMap::Grassland,
            random_seed: None,
        }
    }
}

/// The loop a session runs on, set once the loop exists (Java's `setGameLoop`).
#[derive(Clone)]
pub struct LoopLink {
    pub handle: Arc<GameLoopHandle>,
    pub actions: GameActionSender<GameContext>,
}

// Emote input runs on a STOMP inbound thread, not on the loop thread, so several requests for the
// same side can race here. The deadline is read and swapped with compareAndSet instead of a lock;
// a losing thread's emote is simply dropped, which is the cooldown's own contract.
const EMOTE_COOLDOWN_MILLIS: i64 = 3_000;

/// Stores the session information and sends the frame information to the clients.
pub struct SessionObject {
    session_id: String,
    left_user_id: AtomicI64,
    right_user_id: AtomicI64,
    template: Arc<dyn FrameSink>,
    url: String,
    // STOMP destinations are fixed strings, so they are built once instead of formatted on every
    // send. The broadcast one never changes; the per-user ones are rebuilt when a user id changes.
    broadcast_destination: String,
    left_user_destination: RwLock<String>,
    right_user_destination: RwLock<String>,
    left_user_card_deck: CardDeck,
    right_user_card_deck: CardDeck,
    left_deck_card_ids: RwLock<Vec<i64>>,
    right_deck_card_ids: RwLock<Vec<i64>>,
    ping_checker: Mutex<PingChecker>,
    session_type: SessionType,
    scenario_id: Option<i64>,
    // Decided before the session is created and read twice: by the creation response, and by the
    // loop when it spawns the terrain. Both must see this one value, so nothing re-rolls it.
    map: GameMap,
    random_seed: i64,
    // Session ids are random UUIDs, so a room list ordered by id says nothing about age. The
    // admin page needs this to tell a session created seconds ago from one that has been running
    // for a while.
    created_at: SystemTime,
    left_emote_cooldown_until_millis: AtomicI64,
    right_emote_cooldown_until_millis: AtomicI64,
    game_loop: OnceLock<LoopLink>,
    // Resolved by the loop's init before the first frame and read on the loop thread afterwards,
    // so a bot takeover or the match end never queries the database. Per session on purpose: the
    // admin server edits bot_personas directly, so a shared cache would go stale.
    bot_personas: RwLock<HashMap<i64, BotPersona>>,
    novice_progresses: RwLock<HashMap<i64, f64>>,
    // Each side's rating, read on the request thread together with the takeover information so
    // the loop's init does not wait on the database. Absent when the creator did not read it.
    ratings_at_start: RwLock<HashMap<i64, RatingRef>>,
    // Wired by GameLoop::initialize_loop. A session with no registry has no spectators.
    spectator_subscription_registry: RwLock<Option<Arc<dyn SpectatorSubscriptionRegistry>>>,
    // Magic ids each human user owns, read once on the request thread when the session is created
    // (or when a debug user joins) so the cast on the loop thread is a set lookup, not a query.
    // A magic bought mid-match is not seen until the next session.
    owned_magic_ids_by_user: RwLock<HashMap<i64, Arc<HashSet<i64>>>>,
}

impl fmt::Debug for SessionObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionObject")
            .field("session_id", &self.session_id)
            .field("left_user_id", &self.get_left_user_id())
            .field("right_user_id", &self.get_right_user_id())
            .field("session_type", &self.session_type)
            .finish_non_exhaustive()
    }
}

fn read<T: Clone>(lock: &RwLock<T>) -> T {
    lock.read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn write<T>(lock: &RwLock<T>, value: T) {
    *lock
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = value;
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

impl SessionObject {
    pub fn new(config: SessionConfig, template: Arc<dyn FrameSink>) -> Arc<Self> {
        let SessionConfig {
            session_id,
            left_user_id,
            right_user_id,
            left_user_cards,
            right_user_cards,
            session_type,
            scenario_id,
            map,
            random_seed,
        } = config;
        let url = format!("/game/{session_id}/frameInfos");
        let broadcast_destination = format!("{url}/0");
        let random_seed = random_seed.unwrap_or_else(|| JavaRandom::from_entropy().next_long());
        let left_deck_seed = deck_seed_deriver::for_left_deck(random_seed);
        let right_deck_seed = deck_seed_deriver::for_right_deck(random_seed);
        trace!(
            "[Session] randomSeed={}, leftDeckSeed={}, rightDeckSeed={}, sessionId={}",
            random_seed, left_deck_seed, right_deck_seed, session_id
        );
        Arc::new(Self {
            left_user_destination: RwLock::new(format!("{url}/{left_user_id}")),
            right_user_destination: RwLock::new(format!("{url}/{right_user_id}")),
            left_user_card_deck: CardDeck::with_seed(&left_user_cards, left_deck_seed),
            right_user_card_deck: CardDeck::with_seed(&right_user_cards, right_deck_seed),
            left_deck_card_ids: RwLock::new(left_user_cards),
            right_deck_card_ids: RwLock::new(right_user_cards),
            // Both callbacks fire on the ping scheduler thread. Swapping a bot in or out changes
            // what the next frame ticks, so the work is queued for the loop thread instead of
            // applied there (see `route_ping_event`).
            ping_checker: Mutex::new(PingChecker::new(
                left_user_id,
                right_user_id,
                Instant::now(),
            )),
            session_id,
            left_user_id: AtomicI64::new(left_user_id),
            right_user_id: AtomicI64::new(right_user_id),
            template,
            url,
            broadcast_destination,
            session_type,
            scenario_id,
            map,
            random_seed,
            created_at: SystemTime::now(),
            left_emote_cooldown_until_millis: AtomicI64::new(0),
            right_emote_cooldown_until_millis: AtomicI64::new(0),
            game_loop: OnceLock::new(),
            bot_personas: RwLock::new(HashMap::new()),
            novice_progresses: RwLock::new(HashMap::new()),
            ratings_at_start: RwLock::new(HashMap::new()),
            spectator_subscription_registry: RwLock::new(None),
            owned_magic_ids_by_user: RwLock::new(HashMap::new()),
        })
    }

    // ---- getters ----

    pub fn get_session_id(&self) -> &str {
        &self.session_id
    }

    pub fn get_left_user_id(&self) -> i64 {
        self.left_user_id.load(Ordering::Acquire)
    }

    pub fn get_right_user_id(&self) -> i64 {
        self.right_user_id.load(Ordering::Acquire)
    }

    pub fn get_url(&self) -> &str {
        &self.url
    }

    pub fn get_broadcast_destination(&self) -> &str {
        &self.broadcast_destination
    }

    /// A copy of the left deck as dealt at creation. `GameContext::init` hands it to the session
    /// data, which owns the deck from then on (Java hands over the same instance).
    pub fn get_left_user_card_deck(&self) -> CardDeck {
        self.left_user_card_deck.clone()
    }

    pub fn get_right_user_card_deck(&self) -> CardDeck {
        self.right_user_card_deck.clone()
    }

    pub fn get_left_deck_card_ids(&self) -> Vec<i64> {
        read(&self.left_deck_card_ids)
    }

    pub fn get_right_deck_card_ids(&self) -> Vec<i64> {
        read(&self.right_deck_card_ids)
    }

    pub fn get_session_type(&self) -> SessionType {
        self.session_type
    }

    pub fn get_scenario_id(&self) -> Option<i64> {
        self.scenario_id
    }

    pub fn get_map(&self) -> GameMap {
        self.map
    }

    pub fn get_random_seed(&self) -> i64 {
        self.random_seed
    }

    pub fn get_created_at(&self) -> SystemTime {
        self.created_at
    }

    pub fn set_owned_magic_ids(&self, user_id: i64, magic_ids: HashSet<i64>) {
        self.owned_magic_ids_by_user
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(user_id, Arc::new(magic_ids));
    }

    /// Empty for a user whose owned magics were never loaded, so such a user owns nothing.
    pub fn get_owned_magic_ids(&self, user_id: i64) -> Arc<HashSet<i64>> {
        self.owned_magic_ids_by_user
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&user_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn get_user_side(&self, user_id: i64) -> Option<Master> {
        if user_id == self.get_left_user_id() {
            Some(Master::LeftPlayer)
        } else if user_id == self.get_right_user_id() {
            Some(Master::RightPlayer)
        } else {
            None
        }
    }

    /// The user id playing that side, or `None` when the side is unknown. The reverse of
    /// [`get_user_side`](Self::get_user_side): the bot input path carries only the side, so
    /// anything that has to name the caster - match statistics, for one - resolves the id back
    /// through here.
    pub fn get_user_id(&self, master: Master) -> Option<i64> {
        match master {
            Master::LeftPlayer => Some(self.get_left_user_id()),
            Master::RightPlayer => Some(self.get_right_user_id()),
            Master::None => None,
        }
    }

    pub fn is_left_bot(&self) -> bool {
        self.get_left_user_id() < 0
    }

    pub fn is_right_bot(&self) -> bool {
        self.get_right_user_id() < 0
    }

    // ---- bot takeover information ----

    pub fn put_bot_persona(&self, participant_id: i64, persona: BotPersona) {
        self.bot_personas
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(participant_id, persona);
    }

    /// The persona loaded for that participant at session creation; humans and unknown ids get
    /// `BotPersona.DEFAULT`.
    pub fn get_bot_persona(&self, participant_id: i64) -> BotPersona {
        self.bot_personas
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&participant_id)
            .cloned()
            .unwrap_or_else(BotPersona::default_persona)
    }

    pub fn put_novice_progress(&self, participant_id: i64, progress: f64) {
        self.novice_progresses
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(participant_id, progress);
    }

    /// The tutorial progress loaded for that participant at session creation; 1.0 when none was
    /// loaded.
    pub fn get_novice_progress(&self, participant_id: i64) -> f64 {
        self.novice_progresses
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&participant_id)
            .copied()
            .unwrap_or(1.0)
    }

    /// Whether the takeover information for that participant was already loaded, so the loop's
    /// init does not read it a second time.
    pub fn has_takeover_info(&self, participant_id: i64) -> bool {
        self.novice_progresses
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(&participant_id)
    }

    // ---- ratings ----

    pub fn put_rating_at_start(&self, participant_id: i64, rating: RatingRef) {
        self.ratings_at_start
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(participant_id, rating);
    }

    /// The rating read for that participant at session creation, if the creator read one.
    pub fn get_rating_at_start(&self, participant_id: i64) -> Option<RatingRef> {
        self.ratings_at_start
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&participant_id)
            .copied()
    }

    // ---- the loop ----

    /// `setGameLoop`. Set once; a second call is ignored.
    pub fn set_game_loop(&self, link: LoopLink) {
        if self.game_loop.set(link).is_err() {
            warn!(
                "[Session] game loop already set; sessionId: {}",
                self.session_id
            );
        }
    }

    pub fn get_game_loop(&self) -> Option<&LoopLink> {
        self.game_loop.get()
    }

    /// `getGameContext().submitAction(name, action)`. Returns false when the session has no loop
    /// yet or the queue is full.
    pub fn submit_action(
        &self,
        name: impl Into<String>,
        action: impl FnOnce(&GameContext) + Send + 'static,
    ) -> bool {
        match self.game_loop.get() {
            Some(link) => link.actions.submit(name, action),
            None => {
                warn!(
                    "[Session] no game loop to run an action on; sessionId: {}",
                    self.session_id
                );
                false
            }
        }
    }

    pub fn set_spectator_subscription_registry(
        &self,
        registry: Option<Arc<dyn SpectatorSubscriptionRegistry>>,
    ) {
        write(&self.spectator_subscription_registry, registry);
    }

    // ---- pings ----

    /// `getPingChecker().ping(userId)`, with the recovery callback routed to the loop.
    pub fn ping(&self, user_id: i64) {
        let event = self.lock_ping_checker().ping(user_id, Instant::now());
        if let Some(event) = event {
            self.route_ping_event(event);
        }
    }

    /// Fires the ping timeouts that are due. Java's `PingChecker` schedules each timeout on its
    /// own scheduler; the server calls this periodically instead.
    pub fn poll_ping_timeouts(&self) {
        let events = self.lock_ping_checker().poll_timeouts(Instant::now());
        for event in events {
            self.route_ping_event(event);
        }
    }

    pub fn close_ping_checker(&self) {
        self.lock_ping_checker().close();
    }

    pub fn is_disconnected(&self, user_id: i64) -> bool {
        self.lock_ping_checker().is_disconnected(user_id)
    }

    fn lock_ping_checker(&self) -> MutexGuard<'_, PingChecker> {
        self.ping_checker
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn route_ping_event(&self, event: PingEvent) {
        match event {
            PingEvent::NonPing(user_id) => self.submit_bot_toggle(
                user_id,
                "activateBot",
                WordOnlineLoop::activate_bot_for_user,
            ),
            PingEvent::Recovered(user_id) => self.submit_bot_toggle(
                user_id,
                "deactivateBot",
                WordOnlineLoop::deactivate_bot_for_user,
            ),
        }
    }

    fn submit_bot_toggle(&self, user_id: i64, action_name: &str, toggle: fn(&GameContext, i64)) {
        if self.get_user_side(user_id).is_none() {
            return;
        }
        self.submit_action(action_name, move |game_context| {
            toggle(game_context, user_id)
        });
    }

    // ---- sending ----

    /// Sends the frame information to one user. Bots (negative user ids) get nothing.
    pub fn send_frame_info(&self, user_id: i64, data: FrameMessage<'_>) {
        if user_id < 0 {
            return;
        }
        let destination = self.destination_for(user_id);
        self.template.convert_and_send(&destination, data);
    }

    /// Broadcasts the frame information to spectators (user id 0).
    pub fn broadcast_frame_info(&self, data: FrameMessage<'_>) {
        if !self.has_spectators() {
            return;
        }
        self.template
            .convert_and_send(&self.broadcast_destination, data);
    }

    /// Serializing a broadcast nobody subscribed to costs a full JSON encode per frame, which the
    /// broker then drops. Callers check this before building the payload.
    pub fn has_spectators(&self) -> bool {
        let registry = read(&self.spectator_subscription_registry);
        registry.is_some_and(|registry| registry.has_subscribers(&self.broadcast_destination))
    }

    /// Sends bot telemetry through the same destinations used for frame information.
    pub fn send_bot_thought(&self, data: FrameMessage<'_>) {
        self.send_to_both_players_and_spectators(data);
    }

    /// Sends an emote through the same destinations used for frame information.
    pub fn send_emote(&self, data: FrameMessage<'_>) {
        self.send_to_both_players_and_spectators(data);
    }

    fn send_to_both_players_and_spectators(&self, data: FrameMessage<'_>) {
        let left_user_id = self.get_left_user_id();
        let right_user_id = self.get_right_user_id();
        self.send_frame_info(left_user_id, data);
        if right_user_id != left_user_id {
            self.send_frame_info(right_user_id, data);
        }
        self.broadcast_frame_info(data);
    }

    /// Consumes the emote cooldown for `side` if it is currently free. Returns true when the
    /// caller may send the emote, false when it lands inside the previous emote's cooldown window
    /// and must be dropped silently.
    pub fn try_consume_emote_cooldown(&self, side: Option<Master>) -> bool {
        let cooldown_until_millis = match side {
            Some(Master::LeftPlayer) => &self.left_emote_cooldown_until_millis,
            Some(Master::RightPlayer) => &self.right_emote_cooldown_until_millis,
            _ => return false,
        };

        let now = now_millis();
        let previous_deadline = cooldown_until_millis.load(Ordering::Acquire);
        if now < previous_deadline {
            return false;
        }

        cooldown_until_millis
            .compare_exchange(
                previous_deadline,
                now + EMOTE_COOLDOWN_MILLIS,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    fn destination_for(&self, user_id: i64) -> String {
        if user_id == self.get_left_user_id() {
            return read(&self.left_user_destination);
        }
        if user_id == self.get_right_user_id() {
            return read(&self.right_user_destination);
        }
        self.user_destination(user_id)
    }

    fn user_destination(&self, user_id: i64) -> String {
        format!("{}/{}", self.url, user_id)
    }

    // ---- debug ----

    /// Called from the debug HTTP endpoint, off the loop thread. The hand and the deck are plain
    /// loop-thread collections, so resetting them is queued like any other input. The user id
    /// assignment stays inline because callers read it back straight after the call.
    pub fn set_left_user(&self, user_id: i64, cards: Vec<i64>) {
        self.left_user_id.store(user_id, Ordering::Release);
        write(&self.left_deck_card_ids, cards.clone());
        write(&self.left_user_destination, self.user_destination(user_id));
        self.submit_action("setLeftUserDeck", move |game_context| {
            let session_data = game_context.get_game_session_data();
            session_data.left_player_data.borrow_mut().cards.clear();
            if let Some(deck) = session_data.left_card_deck.borrow_mut().as_mut() {
                deck.set_cards(&cards);
            }
        });
    }

    pub fn set_right_user(&self, user_id: i64, cards: Vec<i64>) {
        self.right_user_id.store(user_id, Ordering::Release);
        write(&self.right_deck_card_ids, cards.clone());
        write(&self.right_user_destination, self.user_destination(user_id));
        self.submit_action("setRightUserDeck", move |game_context| {
            let session_data = game_context.get_game_session_data();
            session_data.right_player_data.borrow_mut().cards.clear();
            if let Some(deck) = session_data.right_card_deck.borrow_mut().as_mut() {
                deck.set_cards(&cards);
            }
        });
    }
}

impl fmt::Display for SessionObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (is_running, fps) = match self.game_loop.get() {
            Some(link) => (link.handle.is_running(), link.handle.current_fps()),
            None => (false, 0.0),
        };
        write!(
            f,
            "Session(users: [{}, {}], isRunning: {}, currentFps: {:.2})",
            self.get_left_user_id(),
            self.get_right_user_id(),
            is_running,
            fps
        )
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! A recording `FrameSink` and a switchable spectator registry for the loop and frame tests
    //! (the Java tests mock `SimpMessagingTemplate` and `SpectatorSubscriptionRegistry`).

    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[derive(Default)]
    pub struct RecordingSink {
        pub sent: Mutex<Vec<(String, serde_json::Value)>>,
    }

    impl RecordingSink {
        pub fn sent_to(&self, destination: &str) -> Vec<serde_json::Value> {
            self.sent
                .lock()
                .unwrap()
                .iter()
                .filter(|(to, _)| to == destination)
                .map(|(_, payload)| payload.clone())
                .collect()
        }

        pub fn count_of_type(&self, message_type: &str) -> usize {
            self.sent
                .lock()
                .unwrap()
                .iter()
                .filter(|(_, payload)| payload["type"] == message_type)
                .count()
        }
    }

    impl FrameSink for RecordingSink {
        fn convert_and_send(&self, destination: &str, message: FrameMessage<'_>) {
            self.sent.lock().unwrap().push((
                destination.to_string(),
                serde_json::to_value(message).unwrap(),
            ));
        }
    }

    #[derive(Default)]
    pub struct SwitchableRegistry {
        pub subscribed: AtomicBool,
    }

    impl SwitchableRegistry {
        pub fn set(&self, subscribed: bool) {
            self.subscribed.store(subscribed, Ordering::SeqCst);
        }
    }

    impl SpectatorSubscriptionRegistry for SwitchableRegistry {
        fn has_subscribers(&self, destination: &str) -> bool {
            destination.ends_with("/0") && self.subscribed.load(Ordering::SeqCst)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use crate::game::dto::emote::Emote;
    use crate::game::dto::frame::emote_frame_dto::EmoteFrameDto;

    fn session(sink: Arc<RecordingSink>) -> Arc<SessionObject> {
        SessionObject::new(SessionConfig::new("session-1", 11, 22), sink)
    }

    #[test]
    fn disconnect_reason_survives_ping_cleanup_and_recovery_before_loss_is_normal() {
        use crate::game::service::result_checker::{ResultChecker, StandardResultChecker};
        let session = session(Arc::new(RecordingSink::default()));
        session
            .lock_ping_checker()
            .poll_timeouts(Instant::now() + std::time::Duration::from_secs(31));
        let disconnected = StandardResultChecker::new(session.clone());
        disconnected.set_loser(Master::LeftPlayer);
        assert_eq!(disconnected.get_end_reason(), Some("DISCONNECT"));
        session.ping(11);
        let recovered = StandardResultChecker::new(session.clone());
        recovered.set_loser(Master::LeftPlayer);
        assert_eq!(recovered.get_end_reason(), None);
        session.close_ping_checker();
        assert_eq!(disconnected.get_end_reason(), Some("DISCONNECT"));
    }

    #[test]
    fn sends_to_per_user_destinations_and_skips_bots() {
        let sink = Arc::new(RecordingSink::default());
        let session = session(sink.clone());
        let emote = EmoteFrameDto::new(Master::LeftPlayer, Emote::Taunt);

        session.send_frame_info(11, FrameMessage::Emote(&emote));
        session.send_frame_info(-3, FrameMessage::Emote(&emote));

        assert_eq!(sink.sent_to("/game/session-1/frameInfos/11").len(), 1);
        assert_eq!(sink.sent.lock().unwrap().len(), 1);
    }

    #[test]
    fn has_spectators_follows_the_registry() {
        let sink = Arc::new(RecordingSink::default());
        let session = session(sink);
        assert!(!session.has_spectators());

        let registry = Arc::new(SwitchableRegistry::default());
        session.set_spectator_subscription_registry(Some(registry.clone()));
        assert!(!session.has_spectators());
        registry.set(true);
        assert!(session.has_spectators());
    }

    #[test]
    fn emote_cooldown_drops_the_second_emote() {
        let session = session(Arc::new(RecordingSink::default()));
        assert!(session.try_consume_emote_cooldown(Some(Master::LeftPlayer)));
        assert!(!session.try_consume_emote_cooldown(Some(Master::LeftPlayer)));
        assert!(session.try_consume_emote_cooldown(Some(Master::RightPlayer)));
        assert!(!session.try_consume_emote_cooldown(None));
    }

    #[test]
    fn sides_and_ids_resolve_both_ways() {
        let session = SessionObject::new(
            SessionConfig::new("s", 5, -7),
            Arc::new(RecordingSink::default()),
        );
        assert_eq!(session.get_user_side(5), Some(Master::LeftPlayer));
        assert_eq!(session.get_user_side(-7), Some(Master::RightPlayer));
        assert_eq!(session.get_user_side(9), None);
        assert_eq!(session.get_user_id(Master::RightPlayer), Some(-7));
        assert!(session.is_right_bot() && !session.is_left_bot());
    }

    #[test]
    fn decks_are_dealt_from_the_session_seed() {
        let mut config = SessionConfig::new("s", 1, 2);
        config.left_user_cards = (1..=10).collect();
        config.random_seed = Some(0x0123_4567_89ab_cdef);
        let session = SessionObject::new(config, Arc::new(RecordingSink::default()));
        let expected = CardDeck::with_seed(
            &(1..=10).collect::<Vec<_>>(),
            deck_seed_deriver::for_left_deck(0x0123_4567_89ab_cdef),
        );
        assert_eq!(
            session.get_left_user_card_deck().remaining_cards(),
            expected.remaining_cards()
        );
    }
}
