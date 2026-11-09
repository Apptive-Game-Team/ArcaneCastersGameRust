use super::closest_enemy_detector::ClosestEnemyDetector;
use super::detector::{Detector, TargetFilter};
use super::target_mask::TargetMask;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::service::game_context::GameContext;
use crate::game::util::combat_range;

/// 사거리 안에서는 공중 적을 우선하고, 없으면 가장 가까운 적을 선택합니다.
pub struct AirPriorityEnemyDetector {
    air: ClosestEnemyDetector,
    closest: ClosestEnemyDetector,
    priority_range: f64,
}

impl AirPriorityEnemyDetector {
    pub fn new(game_context: &GameContext, priority_range: f64) -> Self {
        Self {
            air: ClosestEnemyDetector::new(game_context, TargetMask::Air.bit()),
            closest: ClosestEnemyDetector::new(game_context, TargetMask::Any.bit()),
            priority_range,
        }
    }
}

impl Detector for AirPriorityEnemyDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        self.air
            .detect_with(self_object, &|candidate| {
                combat_range::contains(self_object, candidate, self.priority_range)
                    && filter(candidate)
            })
            .or_else(|| self.closest.detect_with(self_object, filter))
    }
}
