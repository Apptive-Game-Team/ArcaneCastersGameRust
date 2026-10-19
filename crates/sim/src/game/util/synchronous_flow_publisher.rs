//! Port of `J/game/util/SynchronousFlowPublisher.java`.
//!
//! Java implements `Flow.Publisher` with per-subscriber demand. Every subscriber in the server
//! requests one item in `onSubscribe` and one more in each `onNext`, so demand never runs out,
//! and none reacts to `onComplete`. As AGENTS.md prescribes, the Rust port is a plain callback
//! list: a subscriber is a closure, and the returned [`FlowSubscription`] is its `cancel()`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

type Callback<T> = Rc<dyn Fn(&T)>;

struct Entry<T> {
    id: u64,
    callback: Callback<T>,
}

struct Inner<T> {
    entries: RefCell<Vec<Entry<T>>>,
    next_id: Cell<u64>,
    closed: Cell<bool>,
}

pub struct SynchronousFlowPublisher<T> {
    inner: Rc<Inner<T>>,
}

impl<T: 'static> Default for SynchronousFlowPublisher<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: 'static> SynchronousFlowPublisher<T> {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(Inner {
                entries: RefCell::new(Vec::new()),
                next_id: Cell::new(0),
                closed: Cell::new(false),
            }),
        }
    }

    /// Registers `callback`. On a closed publisher nothing is registered and the subscription
    /// comes back already canceled, as Java completes such a subscriber at once.
    pub fn subscribe(&self, callback: impl Fn(&T) + 'static) -> FlowSubscription {
        if self.inner.closed.get() {
            return FlowSubscription {
                publisher: None,
                id: 0,
            };
        }
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        self.inner.entries.borrow_mut().push(Entry {
            id,
            callback: Rc::new(callback),
        });
        let publisher: Weak<dyn Unsubscribe> = Rc::downgrade(&self.inner) as Weak<dyn Unsubscribe>;
        FlowSubscription {
            publisher: Some(publisher),
            id,
        }
    }

    /// Calls every subscriber with `event`, over a snapshot: a subscriber may cancel itself or
    /// subscribe another one from inside its callback (Java uses a `CopyOnWriteArrayList`).
    /// A subscriber canceled earlier in the same publish is not called.
    pub fn publish(&self, event: &T) {
        if self.inner.closed.get() {
            return;
        }
        let snapshot: Vec<(u64, Callback<T>)> = self
            .inner
            .entries
            .borrow()
            .iter()
            .map(|entry| (entry.id, entry.callback.clone()))
            .collect();
        for (id, callback) in snapshot {
            let still_subscribed = self.inner.entries.borrow().iter().any(|e| e.id == id);
            if still_subscribed {
                callback(event);
            }
        }
    }

    pub fn close(&self) {
        self.inner.closed.set(true);
        let drained = std::mem::take(&mut *self.inner.entries.borrow_mut());
        drop(drained);
    }

    pub fn is_closed(&self) -> bool {
        self.inner.closed.get()
    }

    pub fn subscriber_count(&self) -> usize {
        self.inner.entries.borrow().len()
    }
}

trait Unsubscribe {
    fn unsubscribe(&self, id: u64);
}

impl<T> Unsubscribe for Inner<T> {
    fn unsubscribe(&self, id: u64) {
        let removed = {
            let mut entries = self.entries.borrow_mut();
            entries
                .iter()
                .position(|entry| entry.id == id)
                .map(|index| entries.remove(index))
        };
        // dropped outside the borrow: the callback may own something whose drop re-enters
        drop(removed);
    }
}

/// The handle `subscribe` returns. `cancel` stops further callbacks; dropping the handle does
/// not cancel, as in Java.
#[derive(Clone)]
pub struct FlowSubscription {
    publisher: Option<Weak<dyn Unsubscribe>>,
    id: u64,
}

impl FlowSubscription {
    pub fn cancel(&self) {
        if let Some(publisher) = self.publisher.as_ref().and_then(Weak::upgrade) {
            publisher.unsubscribe(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_to_every_subscriber_until_canceled() {
        let publisher = SynchronousFlowPublisher::<i32>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        let subscription = publisher.subscribe(move |value| sink.borrow_mut().push(*value));

        publisher.publish(&1);
        subscription.cancel();
        publisher.publish(&2);

        assert_eq!(*seen.borrow(), [1]);
    }

    #[test]
    fn a_subscriber_may_cancel_itself_while_being_called() {
        let publisher = SynchronousFlowPublisher::<i32>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let own: Rc<RefCell<Option<FlowSubscription>>> = Rc::new(RefCell::new(None));
        let (sink, handle) = (seen.clone(), own.clone());
        let subscription = publisher.subscribe(move |value| {
            sink.borrow_mut().push(*value);
            if let Some(subscription) = handle.borrow().as_ref() {
                subscription.cancel();
            }
        });
        *own.borrow_mut() = Some(subscription);

        publisher.publish(&1);
        publisher.publish(&2);

        assert_eq!(*seen.borrow(), [1]);
    }

    #[test]
    fn a_closed_publisher_accepts_and_sends_nothing() {
        let publisher = SynchronousFlowPublisher::<i32>::new();
        let seen = Rc::new(Cell::new(0));
        let sink = seen.clone();
        publisher.subscribe(move |_| sink.set(sink.get() + 1));
        publisher.close();
        let late = seen.clone();
        publisher.subscribe(move |_| late.set(late.get() + 1));

        publisher.publish(&1);

        assert_eq!(seen.get(), 0);
        assert_eq!(publisher.subscriber_count(), 0);
    }
}
