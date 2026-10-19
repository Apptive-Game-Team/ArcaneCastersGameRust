//! Port of `J/game/domain/object/component/magic/VineHitTracker.java`.

use std::cell::RefCell;
use std::collections::HashSet;

use crate::game::domain::object::component::on_start_attacker::HitTracker;

#[derive(Debug, Default)]
pub struct VineHitTracker {
    damaged_object_ids: RefCell<HashSet<i32>>,
}

impl VineHitTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// True the first time `game_object_id` is marked.
    pub fn mark_if_first_hit(&self, game_object_id: i32) -> bool {
        self.damaged_object_ids.borrow_mut().insert(game_object_id)
    }

    pub fn hit_count(&self) -> usize {
        self.damaged_object_ids.borrow().len()
    }
}

impl HitTracker for VineHitTracker {
    fn mark_if_first_hit(&self, id: i32) -> bool {
        VineHitTracker::mark_if_first_hit(self, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // J/.../component/magic/VineHitTrackerTest.java
    #[test]
    fn counts_each_damaged_object_only_once() {
        let tracker = VineHitTracker::new();

        assert!(tracker.mark_if_first_hit(10));
        assert!(!tracker.mark_if_first_hit(10));
        assert!(tracker.mark_if_first_hit(20));
        assert_eq!(tracker.hit_count(), 2);
    }
}
