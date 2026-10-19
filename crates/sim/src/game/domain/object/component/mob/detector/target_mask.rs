//! Port of `J/game/domain/object/component/mob/detector/TargetMask.java`.

use crate::game::config::game_config;
use crate::game::domain::object::game_object::GameObject;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetMask {
    Ground,
    Air,
    Any,
}

impl TargetMask {
    pub const fn bit(self) -> i32 {
        match self {
            TargetMask::Ground => 1,
            TargetMask::Air => 2,
            TargetMask::Any => 3,
        }
    }

    pub fn of(target: &GameObject) -> i32 {
        if target.get_position().y >= game_config::AERIAL_STANDARD_HEIGHT {
            TargetMask::Air.bit()
        } else {
            TargetMask::Ground.bit()
        }
    }
}
