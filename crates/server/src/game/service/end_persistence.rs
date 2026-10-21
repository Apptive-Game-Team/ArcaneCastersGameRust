//! Java's `GameLoop.endPersistence` and `persistAfterGameEnd`: the writes that follow the result
//! broadcast run on the teardown executor, and the rest of the session teardown waits for them,
//! so the writes keep the order they had when all of them ran inline on the loop thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};

use ac_sim::game::util::panics::panic_message;
use tracing::warn;

use crate::game::config::session_teardown_executor::{SessionTeardownExecutor, TeardownTask};

pub type EndStep = Box<dyn FnOnce() + Send + 'static>;

enum State {
    /// No write was started; whatever follows can run at once.
    Idle,
    /// The writes are running; `next` is the task that waits for them.
    Running {
        next: Option<TeardownTask>,
    },
    Done,
}

pub struct EndPersistence {
    executor: Arc<SessionTeardownExecutor>,
    session_id: String,
    state: Mutex<State>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl EndPersistence {
    pub fn new(executor: Arc<SessionTeardownExecutor>, session_id: &str) -> Arc<Self> {
        Arc::new(Self {
            executor,
            session_id: session_id.to_string(),
            state: Mutex::new(State::Idle),
        })
    }

    /// `persistAfterGameEnd`: runs `steps` in order on the teardown executor. Each step catches
    /// its own failure so the steps after it still run.
    pub fn persist_after_game_end(self: &Arc<Self>, steps: Vec<EndStep>) {
        *lock(&self.state) = State::Running { next: None };
        let persistence = self.clone();
        self.executor.execute(Box::new(move || {
            for step in steps {
                if let Err(payload) = catch_unwind(AssertUnwindSafe(step)) {
                    warn!(
                        "[GameEnd] Failed to persist a match end step; sessionId: {}: {}",
                        persistence.session_id,
                        panic_message(payload.as_ref())
                    );
                }
            }
            let next = match std::mem::replace(&mut *lock(&persistence.state), State::Done) {
                State::Running { next } => next,
                State::Idle | State::Done => None,
            };
            if let Some(next) = next {
                next();
            }
        }));
    }

    /// `endPersistence.whenCompleteAsync(task, teardownExecutor)`: runs `task` on the teardown
    /// executor once the writes `persist_after_game_end` started have finished, or at once when
    /// there are none.
    pub fn then_run(&self, task: TeardownTask) {
        let mut state = lock(&self.state);
        match &mut *state {
            State::Running { next } => *next = Some(task),
            State::Idle | State::Done => {
                drop(state);
                self.executor.execute(task);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn recorder() -> (
        Arc<Mutex<Vec<&'static str>>>,
        impl Fn(&'static str) -> EndStep,
    ) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let for_steps = events.clone();
        (events, move |name| {
            let events = for_steps.clone();
            Box::new(move || events.lock().unwrap().push(name))
        })
    }

    #[test]
    fn the_task_waits_for_the_writes_and_a_failing_step_does_not_stop_the_next() {
        let executor = SessionTeardownExecutor::queued();
        let persistence = EndPersistence::new(executor.clone(), "session-1");
        let (events, step) = recorder();
        persistence.persist_after_game_end(vec![
            step("rating"),
            Box::new(|| panic!("boom")),
            step("online"),
        ]);
        let after = events.clone();
        persistence.then_run(Box::new(move || after.lock().unwrap().push("session end")));

        assert!(events.lock().unwrap().is_empty());
        executor.run_queued();

        assert_eq!(*events.lock().unwrap(), ["rating", "online", "session end"]);
    }

    #[test]
    fn the_task_runs_at_once_when_no_write_was_started() {
        let executor = SessionTeardownExecutor::queued();
        let persistence = EndPersistence::new(executor.clone(), "session-1");
        let (events, _) = recorder();
        let after = events.clone();
        persistence.then_run(Box::new(move || after.lock().unwrap().push("session end")));

        executor.run_queued();

        assert_eq!(*events.lock().unwrap(), ["session end"]);
    }

    #[test]
    fn the_task_queued_after_the_writes_finished_still_runs() {
        let executor = SessionTeardownExecutor::new();
        let persistence = EndPersistence::new(executor.clone(), "session-1");
        let (events, step) = recorder();
        persistence.persist_after_game_end(vec![step("rating")]);
        executor.stop_within(Duration::from_secs(5));
        let after = events.clone();
        persistence.then_run(Box::new(move || after.lock().unwrap().push("session end")));

        assert_eq!(*events.lock().unwrap(), ["rating", "session end"]);
    }
}
