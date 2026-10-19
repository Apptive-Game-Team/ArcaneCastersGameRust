//! Port of `J/game/domain/object/component/mob/detector/PriorityEnemyDetector.java`.

use std::rc::Weak;

use super::detector::{Detector, TargetFilter};
use super::target_category::TargetCategory;
use super::target_mask::TargetMask;
use super::target_relation;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;
use crate::game::service::game_context::GameContext;
use crate::game::util::combat_range;

pub struct PriorityEnemyDetector {
    game_context: Weak<GameContext>,
    target_mask: i32,
    max_range: f64,
    priority: Vec<TargetCategory>,
}

impl PriorityEnemyDetector {
    pub fn new(
        game_context: &GameContext,
        target_mask: i32,
        max_range: f64,
        priority: Vec<TargetCategory>,
    ) -> Self {
        Self {
            game_context: game_context.downgrade(),
            target_mask,
            max_range,
            priority,
        }
    }

    fn is_candidate(&self, self_object: &GameObject, target: &GameObject) -> bool {
        if target.get_status() == Status::Destroyed {
            return false;
        }
        if !target_relation::can_attack(self_object, target) {
            return false;
        }
        if !target.has_component::<dyn Damageable>() {
            return false;
        }
        if (TargetMask::of(target) & self.target_mask) == 0 {
            return false;
        }
        if !combat_range::contains(self_object, target, self.max_range) {
            return false;
        }
        self.priority.contains(&TargetCategory::of(target))
    }

    fn priority_index(&self, category: TargetCategory) -> usize {
        self.priority
            .iter()
            .position(|candidate| *candidate == category)
            .unwrap_or(usize::MAX)
    }
}

impl Detector for PriorityEnemyDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        let game_context = self.game_context.upgrade()?;
        let position = self_object.get_position();
        // Stream.min keeps the first of equal elements.
        let mut best: Option<(usize, f64, GameObjectRef)> = None;
        for target in game_context.get_game_objects() {
            if !self.is_candidate(self_object, &target) || !filter(&target) {
                continue;
            }
            let index = self.priority_index(TargetCategory::of(&target));
            let distance = position.distance(target.get_position());
            let better = match &best {
                None => true,
                Some((best_index, best_distance, _)) => {
                    index < *best_index || (index == *best_index && distance < *best_distance)
                }
            };
            if better {
                best = Some((index, distance, target));
            }
        }
        best.map(|(_, _, target)| target)
    }
}
