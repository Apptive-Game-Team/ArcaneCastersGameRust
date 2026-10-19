//! Port of `J/game/config/GameConfig.java`.

use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

pub const X_BOUND: i32 = 9;
pub const Y_BOUND: i32 = 5;

pub const X_MID: i32 = 9;
pub const Y_MID: i32 = 5;

pub const WIDTH: i32 = 18;
pub const HEIGHT: i32 = 10;
pub const GRAVITY_ACCEL: f32 = 4.0;
pub const AERIAL_STANDARD_HEIGHT: f32 = 2.0;
pub const AERIAL_MOB_INIT_HEIGHT: f32 = 3.0;
pub const DROP_MAGIC_INITIAL_HEIGHT: f32 = 10.0;
pub const FALL_THRESHOLD_VELOCITY: f32 = 4.0;
pub const FALL_THRESHOLD: f32 = 0.01;

pub const LEFT_PLAYER_POSITION: Vector3 = Vector3::new(1.0, 0.0, 5.0);
pub const RIGHT_PLAYER_POSITION: Vector3 = Vector3::new(17.0, 0.0, 5.0);

/// `PLAYER_POSITION.get(master)`: `None` for `Master::None`, as the Java table has no entry.
pub fn player_position(master: Master) -> Option<Vector3> {
    match master {
        Master::LeftPlayer => Some(LEFT_PLAYER_POSITION),
        Master::RightPlayer => Some(RIGHT_PLAYER_POSITION),
        Master::None => None,
    }
}

pub const DEFAULT_FLOATING_VELOCITY: f32 = 1.0;
