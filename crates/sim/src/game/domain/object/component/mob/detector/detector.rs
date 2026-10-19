//! Port of `J/game/domain/object/component/mob/detector/Detector.java`.

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

/// `Detector.DETECTING_INTERVAL`, in seconds.
pub const DETECTING_INTERVAL: i32 = 1;

/// A target filter (`Predicate<GameObject>`).
pub type TargetFilter<'a> = &'a dyn Fn(&GameObject) -> bool;

pub trait Detector {
    fn detect(&self, self_object: &GameObject) -> Option<GameObjectRef> {
        self.detect_with(self_object, &|_| true)
    }

    /// `detect(self, filter)`.
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef>;
}
