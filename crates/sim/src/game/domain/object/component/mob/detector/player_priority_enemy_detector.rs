//! Port of `J/game/domain/object/component/mob/detector/PlayerPriorityEnemyDetector.java`.

use super::closest_enemy_detector::ClosestEnemyDetector;
use super::detector::{Detector, TargetFilter};
use super::priority_enemy_detector::PriorityEnemyDetector;
use super::target_category::TargetCategory;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::service::game_context::GameContext;

pub struct PlayerPriorityEnemyDetector {
    player_detector: PriorityEnemyDetector,
    closest_enemy_detector: ClosestEnemyDetector,
}

impl PlayerPriorityEnemyDetector {
    pub fn new(game_context: &GameContext, target_mask: i32) -> Self {
        Self {
            player_detector: PriorityEnemyDetector::new(
                game_context,
                target_mask,
                f64::MAX,
                vec![TargetCategory::Player],
            ),
            closest_enemy_detector: ClosestEnemyDetector::new(game_context, target_mask),
        }
    }
}

impl Detector for PlayerPriorityEnemyDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        self.player_detector
            .detect_with(self_object, filter)
            .or_else(|| self.closest_enemy_detector.detect_with(self_object, filter))
    }
}
