//! Port of `J/game/domain/bot/MotionTracker.java`.

use std::collections::HashMap;

use crate::game::domain::bot::bot_eye::BotEye;
use crate::game::domain::object::vector3::Vector3;

/// Snapshots further apart than this say nothing about how anything is moving now.
pub const MAX_SAMPLE_GAP_SECONDS: f64 = 2.0;

/// Faster than any unit walks. A jump beyond it is a knockback, a teleport or a reused id, and
/// leading by it would aim at nothing.
pub const MAX_TRACKED_SPEED: f64 = 8.0;

/// How fast each object was moving, from where the bot saw it last time and where it sees it
/// now.
///
/// Objects do not carry a velocity the bot could copy: rigid bodies clear theirs every frame. Two
/// snapshots are enough, though, because the bot sees the field every reaction interval anyway.
///
/// Only the brain that owns it reads or writes it, behind the brain's lock; its agent runs one
/// think at a time.
#[derive(Debug, Clone)]
pub struct MotionTracker {
    last_positions: HashMap<i32, Vector3>,
    last_seen_at_seconds: f64,
}

impl Default for MotionTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl MotionTracker {
    pub fn new() -> Self {
        Self {
            last_positions: HashMap::new(),
            last_seen_at_seconds: f64::NAN,
        }
    }

    /// Records this snapshot and returns the velocity, in units per second, of every object seen
    /// in both this one and the last. Empty when there is no usable previous snapshot.
    pub fn observe(&mut self, eye: &BotEye) -> HashMap<i32, Vector3> {
        let now = eye.observed_at_seconds;
        let mut positions: HashMap<i32, Vector3> = HashMap::new();
        for object in &eye.game_object_list {
            positions.insert(object.id, object.position);
        }

        let mut velocities: HashMap<i32, Vector3> = HashMap::new();
        let gap = now - self.last_seen_at_seconds;
        if gap > 0.0 && gap <= MAX_SAMPLE_GAP_SECONDS {
            for (id, position) in &positions {
                let Some(previous) = self.last_positions.get(id) else {
                    continue;
                };
                let velocity = position.subtract(*previous).multiply((1.0 / gap) as f32);
                if velocity.distance(Vector3::ZERO) <= MAX_TRACKED_SPEED {
                    velocities.insert(*id, velocity);
                }
            }
        }

        // An eye with no time stamp cannot be measured against, so it does not become the
        // baseline.
        if !now.is_nan() {
            self.last_positions = positions;
            self.last_seen_at_seconds = now;
        }
        velocities
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    fn eye(time: f64, position: Vector3) -> BotEye {
        let object = BotVisibleObject {
            id: 1,
            master: Master::RightPlayer,
            r#type: PrefabType::FireSpirit,
            position,
            hp: 10,
            mob: true,
            targetable: true,
        };
        BotEye::with_observed_at(vec![object], vec![], 0, 100, time)
    }

    #[test]
    fn measures_velocity_between_two_snapshots() {
        let mut tracker = MotionTracker::new();

        assert!(
            tracker
                .observe(&eye(1.0, Vector3::new(10.0, 0.0, 5.0)))
                .is_empty()
        );
        let velocities = tracker.observe(&eye(1.5, Vector3::new(9.0, 0.0, 5.0)));

        assert_eq!(velocities.get(&1), Some(&Vector3::new(-2.0, 0.0, 0.0)));
    }

    #[test]
    fn snapshots_without_game_time_are_never_measured() {
        let mut tracker = MotionTracker::new();

        tracker.observe(&eye(f64::NAN, Vector3::new(10.0, 0.0, 5.0)));

        assert!(
            tracker
                .observe(&eye(f64::NAN, Vector3::new(9.0, 0.0, 5.0)))
                .is_empty()
        );
    }

    #[test]
    fn snapshots_too_far_apart_say_nothing() {
        let mut tracker = MotionTracker::new();

        tracker.observe(&eye(1.0, Vector3::new(10.0, 0.0, 5.0)));

        assert!(
            tracker
                .observe(&eye(
                    1.0 + MAX_SAMPLE_GAP_SECONDS + 0.1,
                    Vector3::new(9.0, 0.0, 5.0)
                ))
                .is_empty()
        );
    }

    // 넉백이나 순간이동은 이동 속도가 아니다. 그걸 따라 조준하면 허공을 친다.
    #[test]
    fn ignores_jumps_faster_than_any_unit_walks() {
        let mut tracker = MotionTracker::new();

        tracker.observe(&eye(1.0, Vector3::new(2.0, 0.0, 5.0)));

        assert!(
            tracker
                .observe(&eye(1.1, Vector3::new(12.0, 0.0, 5.0)))
                .is_empty()
        );
    }
}
