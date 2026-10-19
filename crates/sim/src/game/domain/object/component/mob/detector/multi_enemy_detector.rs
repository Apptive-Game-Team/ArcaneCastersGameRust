//! Port of `J/game/domain/object/component/mob/detector/MultiEnemyDetector.java`.

use std::rc::Weak;

use super::detector::{Detector, TargetFilter};
use super::target_mask::TargetMask;
use super::target_relation;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;
use crate::game::service::game_context::GameContext;
use crate::game::util::combat_range;

pub struct MultiEnemyDetector {
    game_context: Weak<GameContext>,
    target_mask: i32,
}

impl MultiEnemyDetector {
    pub fn new(game_context: &GameContext, target_mask: i32) -> Self {
        Self {
            game_context: game_context.downgrade(),
            target_mask,
        }
    }

    /// 사거리 안의 적을 거리순으로 정렬해서 최대 maxCount개 리턴
    /// (The enemies in range, nearest first, at most `max_count` of them.)
    pub fn detect_in_range(
        &self,
        self_object: &GameObject,
        max_count: usize,
        max_range: f64,
    ) -> Vec<GameObjectRef> {
        self.detect_in_range_with(self_object, max_count, max_range, &|_| true)
    }

    fn detect_in_range_with(
        &self,
        self_object: &GameObject,
        max_count: usize,
        max_range: f64,
        filter: TargetFilter<'_>,
    ) -> Vec<GameObjectRef> {
        let Some(game_context) = self.game_context.upgrade() else {
            return Vec::new();
        };
        let mut candidates = Vec::new();

        for target in game_context.get_game_objects() {
            if std::ptr::eq(target.as_ref(), self_object) {
                continue;
            }
            if target.get_status() == Status::Destroyed {
                continue;
            }
            if !target_relation::can_attack(self_object, &target) {
                continue;
            }
            if !target.has_component::<dyn Damageable>() {
                continue;
            }
            if (TargetMask::of(&target) & self.target_mask) == 0 {
                continue;
            }
            if !filter(&target) {
                continue;
            }
            if combat_range::contains(self_object, &target, max_range) {
                candidates.push(target);
            }
        }

        // 거리 가까운 순으로 정렬 (nearest first; a stable sort like List.sort)
        let position = self_object.get_position();
        candidates.sort_by(|a, b| {
            position
                .distance(a.get_position())
                .total_cmp(&position.distance(b.get_position()))
        });
        candidates.truncate(max_count);
        candidates
    }
}

impl Detector for MultiEnemyDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        self.detect_in_range_with(self_object, 1, f64::MAX, filter)
            .into_iter()
            .next()
    }
}
