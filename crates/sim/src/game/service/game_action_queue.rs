//! Port of `J/game/service/GameActionQueue.java`.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tracing::{error, warn};

use crate::game::util::panics::panic_message;

/// A well behaved client sends a handful of inputs per frame. Anything past this is a flood, and
/// an unbounded queue would let it grow the session's memory for as long as the match runs.
pub const CAPACITY: usize = 256;

/// One queued action: a closure run on the loop thread with the loop's state `C` (the
/// `GameContext` in a session). It must be `Send` because it is built on the producer's thread.
pub type GameAction<C> = Box<dyn FnOnce(&C) + Send>;

struct QueuedAction<C: ?Sized> {
    name: String,
    action: GameAction<C>,
}

/// Many producers (the STOMP inbound threads, the bot executor, the ping timeout scheduler), one
/// consumer (the loop thread). Producers only enqueue; every queued action runs on the loop
/// thread at the top of a frame, which is what lets the rest of the game state be written
/// without locks.
///
/// Shared as `Arc<GameActionQueue<C>>`; [`GameActionSender`] is the handle other threads keep.
pub struct GameActionQueue<C: ?Sized> {
    actions: Mutex<VecDeque<QueuedAction<C>>>,
    size: AtomicUsize,
}

impl<C: ?Sized> Default for GameActionQueue<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: ?Sized> GameActionQueue<C> {
    pub fn new() -> Self {
        Self {
            actions: Mutex::new(VecDeque::new()),
            size: AtomicUsize::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<QueuedAction<C>>> {
        // actions run outside the lock, so a poisoned lock only means a producer panicked
        // between two plain pushes; the queue itself is intact
        self.actions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Returns false when the queue is full; the action is dropped and never runs.
    pub fn submit(
        &self,
        name: impl Into<String>,
        action: impl FnOnce(&C) + Send + 'static,
    ) -> bool {
        let name = name.into();
        let mut current = self.size.load(Ordering::Acquire);
        loop {
            if current >= CAPACITY {
                warn!(
                    "game action queue is full ({}), dropping action '{}'",
                    CAPACITY, name
                );
                return false;
            }
            match self.size.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }

        self.lock().push_back(QueuedAction {
            name,
            action: Box::new(action),
        });
        true
    }

    /// Runs the actions that were already queued when the drain started. An action that queues
    /// another action leaves it for the next drain rather than extending this one indefinitely.
    /// A failing action must not take the frame down with it, so each one is caught on its own.
    pub fn drain(&self, context: &C) {
        let mut remaining = self.size.load(Ordering::Acquire);
        while remaining > 0 {
            let Some(queued) = self.lock().pop_front() else {
                return;
            };
            self.size.fetch_sub(1, Ordering::AcqRel);

            let QueuedAction { name, action } = queued;
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| action(context))) {
                error!(
                    "game action '{}' failed: {}",
                    name,
                    panic_message(payload.as_ref())
                );
            }
            remaining -= 1;
        }
    }

    pub fn size(&self) -> usize {
        self.size.load(Ordering::Acquire)
    }
}

/// The cross-thread handle to a session's queue: `Send + Sync + Clone`.
pub struct GameActionSender<C: ?Sized> {
    queue: Arc<GameActionQueue<C>>,
}

impl<C: ?Sized> Clone for GameActionSender<C> {
    fn clone(&self) -> Self {
        Self {
            queue: self.queue.clone(),
        }
    }
}

impl<C: ?Sized> GameActionSender<C> {
    pub fn new(queue: Arc<GameActionQueue<C>>) -> Self {
        Self { queue }
    }

    /// `GameContext.submitAction`: false when the queue is full and the action was dropped.
    pub fn submit(
        &self,
        name: impl Into<String>,
        action: impl FnOnce(&C) + Send + 'static,
    ) -> bool {
        self.queue.submit(name, action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    // The queue is the only thing standing between the loop thread and every other thread that
    // wants to change game state, so the properties the rest of the port relies on are pinned here.

    type Log = Arc<Mutex<Vec<&'static str>>>;

    fn record(log: &Log, entry: &'static str) {
        log.lock().unwrap().push(entry);
    }

    #[test]
    fn runs_queued_actions_in_submission_order() {
        let queue = GameActionQueue::<()>::new();
        let executed: Log = Arc::default();

        let log = executed.clone();
        queue.submit("first", move |_| record(&log, "first"));
        let log = executed.clone();
        queue.submit("second", move |_| record(&log, "second"));

        assert!(executed.lock().unwrap().is_empty());

        queue.drain(&());

        assert_eq!(*executed.lock().unwrap(), ["first", "second"]);
        assert_eq!(queue.size(), 0);
    }

    // Without this a cast that queues another cast could keep the frame running forever.
    #[test]
    fn leaves_actions_queued_during_a_drain_for_the_next_drain() {
        let queue = Arc::new(GameActionQueue::<()>::new());
        let executed: Log = Arc::default();

        let (log, inner_queue) = (executed.clone(), queue.clone());
        queue.submit("outer", move |_| {
            record(&log, "outer");
            let log = log.clone();
            inner_queue.submit("inner", move |_| record(&log, "inner"));
        });

        queue.drain(&());
        assert_eq!(*executed.lock().unwrap(), ["outer"]);

        queue.drain(&());
        assert_eq!(*executed.lock().unwrap(), ["outer", "inner"]);
    }

    // A single bad cast must not take the frame - or the rest of the queue - down with it.
    #[test]
    fn keeps_draining_after_an_action_panics() {
        let queue = GameActionQueue::<()>::new();
        let executed: Log = Arc::default();

        queue.submit("boom", |_| panic!("boom"));
        let log = executed.clone();
        queue.submit("after", move |_| record(&log, "after"));

        queue.drain(&());

        assert_eq!(*executed.lock().unwrap(), ["after"]);
    }

    #[test]
    fn rejects_submissions_once_full_so_a_flood_cannot_grow_the_session() {
        let queue = GameActionQueue::<()>::new();
        let runs = Arc::new(AtomicUsize::new(0));

        for _ in 0..CAPACITY {
            let runs = runs.clone();
            assert!(queue.submit("fill", move |_| {
                runs.fetch_add(1, Ordering::SeqCst);
            }));
        }

        let overflow = runs.clone();
        assert!(!queue.submit("overflow", move |_| {
            overflow.fetch_add(1, Ordering::SeqCst);
        }));

        queue.drain(&());
        assert_eq!(runs.load(Ordering::SeqCst), CAPACITY);
    }

    #[test]
    fn accepts_concurrent_submissions_without_losing_any() {
        let queue = Arc::new(GameActionQueue::<()>::new());
        let producers = 8;
        let per_producer = 20;
        let runs = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(producers));

        let handles: Vec<_> = (0..producers)
            .map(|_| {
                let sender = GameActionSender::new(queue.clone());
                let (runs, start) = (runs.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    for _ in 0..per_producer {
                        let runs = runs.clone();
                        sender.submit("concurrent", move |_| {
                            runs.fetch_add(1, Ordering::SeqCst);
                        });
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        queue.drain(&());
        assert_eq!(runs.load(Ordering::SeqCst), producers * per_producer);
    }
}
