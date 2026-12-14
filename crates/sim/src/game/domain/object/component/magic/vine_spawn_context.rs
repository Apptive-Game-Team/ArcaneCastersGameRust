//! Port of `J/game/domain/object/component/magic/VineSpawnContext.java`.
//!
//! Java passes the tracker to the vine prefab initializer through a `ThreadLocal`, because the
//! initializer runs inside the `GameObject` constructor. A session lives on one thread, so a
//! thread-local does the same job here.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::vine_hit_tracker::VineHitTracker;

thread_local! {
    static CURRENT_DAMAGE: Cell<Option<i32>> = const { Cell::new(None) };
    static CURRENT_TRACKER: RefCell<Option<Rc<VineHitTracker>>> = const { RefCell::new(None) };
}

pub fn current_damage() -> Option<i32> {
    CURRENT_DAMAGE.get()
}

pub fn run_with_damage<R>(damage: i32, action: impl FnOnce() -> R) -> R {
    struct Restore(Option<i32>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT_DAMAGE.set(self.0);
        }
    }

    let _restore = Restore(CURRENT_DAMAGE.replace(Some(damage)));
    action()
}

pub fn current_tracker() -> Option<Rc<VineHitTracker>> {
    CURRENT_TRACKER.with(|current| current.borrow().clone())
}

/// Runs `action` with `tracker` as the current one, and restores the previous one afterwards,
/// also when `action` panics.
pub fn run_with_tracker<R>(tracker: &Rc<VineHitTracker>, action: impl FnOnce() -> R) -> R {
    struct Restore(Option<Rc<VineHitTracker>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            CURRENT_TRACKER.with(|current| *current.borrow_mut() = previous);
        }
    }

    let previous = CURRENT_TRACKER.with(|current| current.replace(Some(tracker.clone())));
    let _restore = Restore(previous);
    action()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_the_previous_tracker_after_a_nested_run() {
        let outer = Rc::new(VineHitTracker::new());
        let inner = Rc::new(VineHitTracker::new());
        assert!(current_tracker().is_none());

        run_with_tracker(&outer, || {
            assert!(Rc::ptr_eq(&current_tracker().unwrap(), &outer));
            run_with_tracker(&inner, || {
                assert!(Rc::ptr_eq(&current_tracker().unwrap(), &inner));
            });
            assert!(Rc::ptr_eq(&current_tracker().unwrap(), &outer));
        });

        assert!(current_tracker().is_none());
    }
}
