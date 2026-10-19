//! The live playgrounds by session id. Java finds a playground through
//! `sessionService.getSessionObject(id).getGameLoop() instanceof PlaygroundLoop`; the port's loop
//! lives on its own thread and is `!Send`, so each playground loop registers its thread-safe face
//! ([`PlaygroundState`]) here when it initializes and removes it when it is dropped.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use super::playground_loop::PlaygroundState;

#[derive(Default)]
pub struct PlaygroundRegistry {
    loops: RwLock<HashMap<String, Arc<PlaygroundState>>>,
}

impl PlaygroundRegistry {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn register(&self, state: Arc<PlaygroundState>) {
        self.loops
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(state.session_id().to_string(), state);
    }

    pub fn get(&self, session_id: &str) -> Option<Arc<PlaygroundState>> {
        self.loops
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(session_id)
            .cloned()
    }

    /// Removes `state` only if it is still the one registered under its id.
    pub fn remove(&self, state: &Arc<PlaygroundState>) {
        let mut loops = self
            .loops
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if loops
            .get(state.session_id())
            .is_some_and(|registered| Arc::ptr_eq(registered, state))
        {
            loops.remove(state.session_id());
        }
    }

    pub fn len(&self) -> usize {
        self.loops
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
