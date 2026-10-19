//! Port of `J/game/config/BotExecutorConfig.java`: the pool the bot ticks run on.
//!
//! A fixed pool with a bounded queue, not a thread per tick: two bots per session and a hundred
//! sessions is up to two hundred bot threads on top of the loop threads, and a run queue that long
//! is what makes a loop thread miss its frame deadline.
//!
//! A job that does not fit in the queue runs on the submitting thread (Java's
//! `CallerRunsPolicy`), never dropped: `BotAgentSystem` gates each bot with a flag that its
//! submitted job clears when it finishes, so a job that never runs would leave that flag set and
//! the bot would never act again. Running the tick on the loop thread costs that frame instead,
//! and pushes back on the thing producing the work.

use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;

use ac_sim::game::service::system::bot_agent_system::{BotThinkExecutor, BotThinkJob};
use tracing::info;

use super::bot_executor_properties::BotExecutorProperties;

pub struct BotThreadPool {
    sender: Mutex<Option<SyncSender<BotThinkJob>>>,
}

impl BotThreadPool {
    pub fn new(properties: &BotExecutorProperties) -> std::io::Result<Arc<Self>> {
        let (sender, receiver) = mpsc::sync_channel::<BotThinkJob>(properties.queue_capacity);
        let receiver = Arc::new(Mutex::new(receiver));
        for index in 0..properties.pool_size {
            let receiver = receiver.clone();
            thread::Builder::new()
                .name(format!("bot-executor-{index}"))
                .spawn(move || run_worker(&receiver))?;
        }
        info!(
            "[BotExecutor] Fixed pool of {} threads, queue capacity {}",
            properties.pool_size, properties.queue_capacity
        );
        Ok(Arc::new(Self {
            sender: Mutex::new(Some(sender)),
        }))
    }

    /// Stops taking jobs; the workers finish what is queued and exit.
    pub fn shutdown(&self) {
        self.sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
    }
}

fn run_worker(receiver: &Mutex<Receiver<BotThinkJob>>) {
    loop {
        let job = {
            let receiver = receiver
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            receiver.recv()
        };
        match job {
            Ok(job) => job(),
            Err(_) => return,
        }
    }
}

impl BotThinkExecutor for BotThreadPool {
    fn submit(&self, job: BotThinkJob) {
        let sender = self
            .sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(sender) = sender else {
            job();
            return;
        };
        match sender.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(job)) | Err(TrySendError::Disconnected(job)) => job(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[test]
    fn runs_jobs_on_the_pool_and_on_the_caller_when_the_queue_is_full() {
        let pool = BotThreadPool::new(&BotExecutorProperties {
            pool_size: 1,
            queue_capacity: 1,
        })
        .unwrap();
        let (release, gate) = mpsc::channel::<()>();
        let gate = Arc::new(Mutex::new(gate));
        let ran = Arc::new(AtomicUsize::new(0));

        // the only worker blocks, the next job fills the queue, the third runs here
        let blocker = gate.clone();
        pool.submit(Box::new(move || {
            let _ = blocker.lock().unwrap().recv();
        }));
        std::thread::sleep(Duration::from_millis(50));
        let queued = ran.clone();
        pool.submit(Box::new(move || {
            queued.fetch_add(1, Ordering::SeqCst);
        }));
        let caller = thread::current().id();
        let ran_on = Arc::new(Mutex::new(None));
        let record = ran_on.clone();
        pool.submit(Box::new(move || {
            *record.lock().unwrap() = Some(thread::current().id());
        }));
        assert_eq!(*ran_on.lock().unwrap(), Some(caller));

        release.send(()).unwrap();
        for _ in 0..100 {
            if ran.load(Ordering::SeqCst) == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ran.load(Ordering::SeqCst), 1);
        pool.shutdown();
    }
}
