//! Port of `J/game/util/CombatRange.java`.
//!
//! The single measure of combat reach. A range is the clear space in front of the source's own
//! collider, not a distance from its centre: a range of 1 means one unit of ground the source can
//! cover, whatever size its body is. The far end is the target's own edge for the same reason, so
//! a range does not have to be inflated to reach a bulky target that the two colliders already
//! hold at arm's length. Height is measured the same way, edge to edge.
//!
//! Whatever places or draws something at a range - a summon point, a debug circle - has to add
//! the source's own radius back with [`reach_from`], or it lands short by exactly that radius
//! and the source spends its attack interval on a target it can never touch.
//!
//! A trigger collider is a hitbox, not a body, so it does not shift the near end: an object that
//! carries only a trigger measures from its centre.

use crate::game::domain::object::game_object::GameObject;

pub fn contains(source: &GameObject, target: &GameObject, range: f64) -> bool {
    vertical_distance(source, target) <= range && horizontal_edge_distance(source, target) <= range
}

pub fn horizontal_edge_distance(source: &GameObject, target: &GameObject) -> f64 {
    let center_distance = source
        .get_position()
        .grounded()
        .distance(target.get_position().grounded());
    (center_distance - radius_of(source) as f64 - radius_of(target) as f64).max(0.0)
}

/// Height gap between the two bodies, edge to edge. A bulky target reaches higher, so a source
/// above it - a drop that burst on its head - measures to its top rather than its centre.
pub fn vertical_distance(source: &GameObject, target: &GameObject) -> f64 {
    let (source_bottom, source_top) = height_span(source);
    let (target_bottom, target_top) = height_span(target);
    (target_bottom - source_top)
        .max(source_bottom - target_top)
        .max(0.0)
}

fn height_span(object: &GameObject) -> (f64, f64) {
    let y = f64::from(object.get_position().y);
    if let Some(collider) = object.first_body_collider()
        && let Some(cylinder) = collider.as_cylinder()
    {
        return (y, y + f64::from(cylinder.get_height()));
    }
    let radius = f64::from(radius_of(object));
    (y - radius, y + radius)
}

/// How far from the source's centre the given range reaches. Use this to position or draw
/// anything the range check is supposed to cover.
pub fn reach_from(source: &GameObject, range: f32) -> f32 {
    radius_of(source) + range
}

pub fn radius_of(game_object: &GameObject) -> f32 {
    game_object
        .first_body_collider()
        .and_then(|collider| collider.horizontal_radius())
        .unwrap_or(0.0)
}
