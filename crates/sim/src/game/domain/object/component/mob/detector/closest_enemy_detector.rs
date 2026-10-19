//! Port of `J/game/domain/object/component/mob/detector/ClosestEnemyDetector.java`.

use std::rc::Weak;

use super::detector::{Detector, TargetFilter};
use super::target_mask::TargetMask;
use super::target_relation;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::service::game_context::GameContext;

pub struct ClosestEnemyDetector {
    game_context: Weak<GameContext>,
    target_mask: i32,
}

impl ClosestEnemyDetector {
    pub fn new(game_context: &GameContext, target_mask: i32) -> Self {
        Self {
            game_context: game_context.downgrade(),
            target_mask,
        }
    }
}

impl Detector for ClosestEnemyDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        let game_context = self.game_context.upgrade()?;
        let mut closest = None;
        let mut closest_distance = f64::MAX;

        for target in game_context.get_game_objects() {
            if !target.is_active() {
                continue;
            }
            if !target_relation::can_attack(self_object, &target)
                || !target.has_component::<dyn Damageable>()
            {
                continue;
            }
            if (TargetMask::of(&target) & self.target_mask) == 0 {
                continue;
            }
            if !filter(&target) {
                continue;
            }

            let distance = self_object.get_position().distance(target.get_position());
            if distance < closest_distance {
                closest_distance = distance;
                closest = Some(target);
            }
        }

        closest
    }
}
