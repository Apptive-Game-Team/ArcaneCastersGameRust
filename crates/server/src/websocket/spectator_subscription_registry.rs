//! Counts live STOMP subscriptions per destination so the game loop can tell whether anyone is
//! listening before it builds a message. Serializing a frame nobody subscribed to still costs
//! the loop thread a full JSON encode before the broker drops it.
//!
//! Every destination is counted, not just spectator ones: the maps are keyed by the
//! subscriptions a client actually holds, which is one or two per connected client, and staying
//! destination agnostic keeps the STOMP address format out of this type.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError, RwLock};

#[derive(Debug, Default)]
pub struct SpectatorSubscriptionRegistry {
    /// destination -> number of live subscriptions. A destination is absent when the count is
    /// zero, so the loop's per-frame question is a single hash lookup.
    subscriber_counts: RwLock<HashMap<String, usize>>,
    /// websocket session id -> (subscription id -> destination). UNSUBSCRIBE carries only the
    /// subscription id, and a dropped connection carries neither, so the destinations a session
    /// holds have to be remembered to be released again.
    destinations_by_session: Mutex<HashMap<String, HashMap<String, String>>>,
}

impl SpectatorSubscriptionRegistry {
    pub fn new() -> SpectatorSubscriptionRegistry {
        SpectatorSubscriptionRegistry::default()
    }

    /// Read once per frame per session on the game loop thread.
    pub fn has_subscribers(&self, destination: &str) -> bool {
        self.counts().contains_key(destination)
    }

    pub fn get_subscriber_count(&self, destination: &str) -> usize {
        self.counts().get(destination).copied().unwrap_or(0)
    }

    pub fn handle_subscribe(
        &self,
        session_id: Option<&str>,
        subscription_id: Option<&str>,
        destination: Option<&str>,
    ) {
        let (Some(session_id), Some(subscription_id), Some(destination)) =
            (session_id, subscription_id, destination)
        else {
            return;
        };
        let replaced = self
            .sessions()
            .entry(session_id.to_string())
            .or_default()
            .insert(subscription_id.to_string(), destination.to_string());
        if replaced.as_deref() == Some(destination) {
            // A repeated SUBSCRIBE with the same id is the same subscription, not a second one.
            return;
        }
        if let Some(replaced) = replaced {
            self.release(&replaced);
        }
        self.retain(destination);
    }

    pub fn handle_unsubscribe(&self, session_id: Option<&str>, subscription_id: Option<&str>) {
        let (Some(session_id), Some(subscription_id)) = (session_id, subscription_id) else {
            return;
        };
        // The now empty map is left in place; the session's disconnect removes it.
        let destination = self
            .sessions()
            .get_mut(session_id)
            .and_then(|destinations| destinations.remove(subscription_id));
        if let Some(destination) = destination {
            self.release(&destination);
        }
    }

    /// A client that drops the connection never sends UNSUBSCRIBE, so this is what keeps the
    /// counts from stranding above zero and broadcasting to nobody for the rest of the session.
    pub fn handle_disconnect(&self, session_id: Option<&str>) {
        let Some(session_id) = session_id else {
            return;
        };
        let destinations = self.sessions().remove(session_id);
        for destination in destinations.into_iter().flat_map(HashMap::into_values) {
            self.release(&destination);
        }
    }

    fn retain(&self, destination: &str) {
        *self
            .counts_mut()
            .entry(destination.to_string())
            .or_insert(0) += 1;
    }

    fn release(&self, destination: &str) {
        let mut counts = self.counts_mut();
        if let Some(count) = counts.get_mut(destination) {
            if *count <= 1 {
                counts.remove(destination);
            } else {
                *count -= 1;
            }
        }
    }

    fn counts(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, usize>> {
        self.subscriber_counts
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn counts_mut(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, usize>> {
        self.subscriber_counts
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashMap<String, String>>> {
        self.destinations_by_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPECTATOR: &str = "/game/session-1/frameInfos/0";

    #[test]
    fn counts_subscribe_and_unsubscribe() {
        let registry = SpectatorSubscriptionRegistry::new();
        assert!(!registry.has_subscribers(SPECTATOR));
        registry.handle_subscribe(Some("ws-1"), Some("sub-0"), Some(SPECTATOR));
        registry.handle_subscribe(Some("ws-2"), Some("sub-0"), Some(SPECTATOR));
        assert_eq!(registry.get_subscriber_count(SPECTATOR), 2);
        registry.handle_unsubscribe(Some("ws-1"), Some("sub-0"));
        assert_eq!(registry.get_subscriber_count(SPECTATOR), 1);
        registry.handle_unsubscribe(Some("ws-2"), Some("sub-0"));
        assert!(!registry.has_subscribers(SPECTATOR));
    }

    #[test]
    fn a_repeated_subscribe_with_the_same_id_counts_once() {
        let registry = SpectatorSubscriptionRegistry::new();
        registry.handle_subscribe(Some("ws-1"), Some("sub-0"), Some(SPECTATOR));
        registry.handle_subscribe(Some("ws-1"), Some("sub-0"), Some(SPECTATOR));
        assert_eq!(registry.get_subscriber_count(SPECTATOR), 1);
    }

    #[test]
    fn reusing_a_subscription_id_moves_the_count() {
        let registry = SpectatorSubscriptionRegistry::new();
        registry.handle_subscribe(Some("ws-1"), Some("sub-0"), Some(SPECTATOR));
        registry.handle_subscribe(
            Some("ws-1"),
            Some("sub-0"),
            Some("/game/session-2/frameInfos/0"),
        );
        assert!(!registry.has_subscribers(SPECTATOR));
        assert!(registry.has_subscribers("/game/session-2/frameInfos/0"));
    }

    #[test]
    fn disconnect_releases_every_subscription_of_the_session() {
        let registry = SpectatorSubscriptionRegistry::new();
        registry.handle_subscribe(Some("ws-1"), Some("sub-0"), Some(SPECTATOR));
        registry.handle_subscribe(
            Some("ws-1"),
            Some("sub-1"),
            Some("/game/session-1/frameInfos/7"),
        );
        registry.handle_disconnect(Some("ws-1"));
        assert!(!registry.has_subscribers(SPECTATOR));
        assert!(!registry.has_subscribers("/game/session-1/frameInfos/7"));
    }

    #[test]
    fn ignores_events_with_missing_headers_and_unknown_sessions() {
        let registry = SpectatorSubscriptionRegistry::new();
        registry.handle_subscribe(Some("ws-1"), None, Some(SPECTATOR));
        registry.handle_unsubscribe(Some("ws-9"), Some("sub-0"));
        registry.handle_disconnect(Some("ws-9"));
        registry.handle_disconnect(None);
        assert!(!registry.has_subscribers(SPECTATOR));
    }
}
