//! The LLM request pool. No Java file maps here: `BotDecisionSourceFactory.newExecutor` builds a
//! `ThreadPoolExecutor` with `pool_size` threads, a queue of `pool_size * 2` and the abort policy,
//! and the decision sources take it as a plain `java.util.concurrent.Executor`.

use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};

use thiserror::Error;
use tracing::warn;

/// One request handed to the pool.
pub type LlmTask = Box<dyn FnOnce() + Send + 'static>;

/// `RejectedExecutionException`: the pool has no room, so the rule brain decides that tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("LLM request pool full")]
pub struct RejectedExecution;

/// `java.util.concurrent.Executor` as the decision sources use it.
pub trait LlmExecutor: Send + Sync {
    /// Runs `task` later on another thread, or refuses it at once. Never blocks the caller.
    fn execute(&self, task: LlmTask) -> Result<(), RejectedExecution>;

    /// `shutdownNow`: stops taking tasks. Tasks already running finish on their own.
    fn shutdown(&self) {}
}

const QUEUE_PER_THREAD: usize = 2;

/// A fixed pool of `pool_size` plain threads named `bot-llm-N`, fed through a channel that holds
/// `pool_size * 2` waiting tasks. A task that finds every thread busy and the queue full is
/// refused, which is Java's abort policy.
///
/// Separate from the bot executor on purpose: that pool runs overflow on the game loop thread,
/// and a blocking HTTP call there would stall the match.
pub struct LlmThreadPool {
    sender: Mutex<Option<SyncSender<LlmTask>>>,
}

impl LlmThreadPool {
    /// `None` when not one thread could be started; the caller then plays every LLM persona with
    /// the rule brain rather than queue requests nothing will run.
    pub fn new(pool_size: usize) -> Option<Arc<LlmThreadPool>> {
        let pool_size = pool_size.max(1);
        let (sender, receiver) = sync_channel::<LlmTask>(pool_size * QUEUE_PER_THREAD);
        let receiver = Arc::new(Mutex::new(receiver));
        let mut started = 0;
        for number in 1..=pool_size {
            let receiver = receiver.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("bot-llm-{number}"))
                .spawn(move || run_worker(&receiver));
            match spawned {
                Ok(_) => started += 1,
                Err(error) => {
                    warn!("[LlmBot] Could not start request thread bot-llm-{number}: {error}")
                }
            }
        }
        if started == 0 {
            return None;
        }
        Some(Arc::new(LlmThreadPool {
            sender: Mutex::new(Some(sender)),
        }))
    }
}

fn run_worker(receiver: &Mutex<Receiver<LlmTask>>) {
    loop {
        let task = {
            let receiver = receiver
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            receiver.recv()
        };
        match task {
            // A task that panics must not take the thread with it; the task itself records the
            // failure before it unwinds out of here.
            Ok(task) => {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task));
            }
            Err(_) => return,
        }
    }
}

impl LlmExecutor for LlmThreadPool {
    fn execute(&self, task: LlmTask) -> Result<(), RejectedExecution> {
        let sender = self
            .sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match sender.as_ref() {
            Some(sender) => sender.try_send(task).map_err(|error| match error {
                TrySendError::Full(_) | TrySendError::Disconnected(_) => RejectedExecution,
            }),
            None => Err(RejectedExecution),
        }
    }

    fn shutdown(&self) {
        // Dropping the sender ends every worker once the queue drains.
        self.sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn runs_tasks_on_named_threads() {
        let pool = LlmThreadPool::new(1).expect("pool");
        let (sender, receiver) = channel();

        pool.execute(Box::new(move || {
            let _ = sender.send(std::thread::current().name().map(str::to_string));
        }))
        .expect("accepted");

        assert_eq!(
            receiver
                .recv_timeout(Duration::from_secs(5))
                .ok()
                .flatten()
                .as_deref(),
            Some("bot-llm-1")
        );
        pool.shutdown();
    }

    #[test]
    fn refuses_a_task_once_every_thread_is_busy_and_the_queue_is_full() {
        let pool = LlmThreadPool::new(1).expect("pool");
        let release = Arc::new(Barrier::new(2));
        let started = Arc::new(Barrier::new(2));
        let ran = Arc::new(AtomicUsize::new(0));
        {
            let (release, started, ran) = (release.clone(), started.clone(), ran.clone());
            pool.execute(Box::new(move || {
                started.wait();
                release.wait();
                ran.fetch_add(1, Ordering::SeqCst);
            }))
            .expect("first runs");
        }
        started.wait();
        for _ in 0..QUEUE_PER_THREAD {
            let ran = ran.clone();
            pool.execute(Box::new(move || {
                ran.fetch_add(1, Ordering::SeqCst);
            }))
            .expect("queued");
        }

        assert_eq!(pool.execute(Box::new(|| {})), Err(RejectedExecution));

        release.wait();
        pool.shutdown();
        assert_eq!(pool.execute(Box::new(|| {})), Err(RejectedExecution));
    }

    #[test]
    fn a_panicking_task_does_not_kill_the_thread() {
        let pool = LlmThreadPool::new(1).expect("pool");
        let (sender, receiver) = channel();

        pool.execute(Box::new(|| panic!("boom"))).expect("accepted");
        pool.execute(Box::new(move || {
            let _ = sender.send(());
        }))
        .expect("accepted");

        assert!(receiver.recv_timeout(Duration::from_secs(5)).is_ok());
        pool.shutdown();
    }
}
