//! Port of `J/game/config/SessionTeardownExecutor.java`.
//!
//! Runs the database and lobby calls that follow a match end, so the loop thread that ended the
//! match does not wait on them. A round trip to the database costs about 190 ms from the US
//! server, and the loop thread used to make a dozen of them between the last frame and the result
//! screen.
//!
//! Java runs each task on its own virtual thread. Rust has no virtual threads, and every task
//! here blocks on I/O, so each task gets its own short-lived OS thread. The pending tasks are
//! counted so that [`stop`](SessionTeardownExecutor::stop) can wait for them while the database
//! pool and the lobby client are still alive. A task submitted after the drain started runs on
//! the caller's thread instead of being dropped, which is the old behaviour.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use ac_sim::game::util::panics::panic_message;
use tracing::warn;

pub type TeardownTask = Box<dyn FnOnce() + Send + 'static>;

// docker stop sends SIGKILL ten seconds after SIGTERM by default, so waiting longer buys nothing.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct State {
    pending: usize,
    draining: bool,
    // Only used by `queued()`: tasks wait here until `run_queued`.
    queue: VecDeque<TeardownTask>,
}

enum Mode {
    Threads,
    /// Tests: tasks wait in a queue until `run_queued`, so a test can look at what has not
    /// happened yet.
    Queued,
}

pub struct SessionTeardownExecutor {
    mode: Mode,
    state: Mutex<State>,
    idle: Condvar,
    next_thread_number: AtomicU64,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SessionTeardownExecutor {
    pub fn new() -> Arc<Self> {
        Self::with_mode(Mode::Threads)
    }

    /// An executor that keeps every task until [`run_queued`](Self::run_queued).
    pub fn queued() -> Arc<Self> {
        Self::with_mode(Mode::Queued)
    }

    fn with_mode(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode,
            state: Mutex::new(State::default()),
            idle: Condvar::new(),
            next_thread_number: AtomicU64::new(0),
        })
    }

    pub fn execute(self: &Arc<Self>, task: TeardownTask) {
        {
            let mut state = lock(&self.state);
            if !state.draining {
                if matches!(self.mode, Mode::Queued) {
                    state.queue.push_back(task);
                    return;
                }
                state.pending += 1;
                drop(state);
                self.spawn(task);
                return;
            }
        }
        task();
    }

    fn spawn(self: &Arc<Self>, task: TeardownTask) {
        let number = self.next_thread_number.fetch_add(1, Ordering::Relaxed);
        let executor = self.clone();
        // The task moves into the thread closure; if the spawn fails it is gone, so it travels
        // through a slot the failure path can take back.
        let slot = Arc::new(Mutex::new(Some(task)));
        let thread_slot = slot.clone();
        let spawned = thread::Builder::new()
            .name(format!("session-teardown-{number}"))
            .spawn(move || {
                let task = thread_slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
                if let Some(task) = task {
                    if let Err(payload) = catch_unwind(AssertUnwindSafe(task)) {
                        warn!(
                            "[SessionTeardown] A teardown task panicked: {}",
                            panic_message(payload.as_ref())
                        );
                    }
                }
                executor.finish_one();
            });
        if spawned.is_err() {
            let task = slot
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some(task) = task {
                task();
            }
            self.finish_one();
        }
    }

    fn finish_one(&self) {
        let mut state = lock(&self.state);
        state.pending -= 1;
        if state.pending == 0 {
            self.idle.notify_all();
        }
    }

    /// Runs every queued task, and the tasks they queue, on the calling thread. Only meaningful
    /// for [`queued`](Self::queued).
    pub fn run_queued(&self) {
        loop {
            let task = lock(&self.state).queue.pop_front();
            match task {
                Some(task) => task(),
                None => return,
            }
        }
    }

    pub fn queued_task_count(&self) -> usize {
        lock(&self.state).queue.len()
    }

    /// Java's `SmartLifecycle.stop`: waits for the pending tasks for up to ten seconds. Tasks
    /// submitted from now on run on the caller's thread.
    pub fn stop(&self) {
        self.stop_within(DRAIN_TIMEOUT);
    }

    pub fn stop_within(&self, timeout: Duration) {
        let mut state = lock(&self.state);
        state.draining = true;
        let (state, wait) = self
            .idle
            .wait_timeout_while(state, timeout, |state| state.pending > 0)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if wait.timed_out() && state.pending > 0 {
            warn!(
                "[SessionTeardown] Pending teardown tasks did not finish within PT{}S",
                timeout.as_secs_f64()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    //! `SessionTeardownExecutorTest`.

    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn runs_a_task_off_the_calling_thread() {
        let executor = SessionTeardownExecutor::new();
        let (sender, receiver) = mpsc::channel();
        executor.execute(Box::new(move || {
            let _ = sender.send(thread::current().name().map(str::to_string));
        }));

        let name = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(name.unwrap().starts_with("session-teardown-"));
    }

    #[test]
    fn stop_waits_for_the_tasks_still_pending() {
        let executor = SessionTeardownExecutor::new();
        let done = Arc::new(AtomicBool::new(false));
        let task_done = done.clone();
        executor.execute(Box::new(move || {
            thread::sleep(Duration::from_millis(200));
            task_done.store(true, Ordering::SeqCst);
        }));

        executor.stop();

        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn a_task_submitted_after_stop_runs_on_the_calling_thread() {
        let executor = SessionTeardownExecutor::new();
        executor.stop();
        let ran_on = Arc::new(Mutex::new(None));
        let recorder = ran_on.clone();
        executor.execute(Box::new(move || {
            *recorder.lock().unwrap() = Some(thread::current().id());
        }));

        assert_eq!(*ran_on.lock().unwrap(), Some(thread::current().id()));
    }

    #[test]
    fn a_panicking_task_does_not_stop_the_drain() {
        let executor = SessionTeardownExecutor::new();
        executor.execute(Box::new(|| panic!("boom")));
        executor.stop();
        assert_eq!(lock(&executor.state).pending, 0);
    }
}
