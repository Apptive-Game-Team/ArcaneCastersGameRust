//! Port of `J/game/domain/object/component/mob/directive/MovementDirective.java`.

use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

/// A component that tells a `BehaviorMob` where to walk. Found with
/// `get_components::<dyn MovementDirective>()`; the component lists it in `component_interfaces!`.
pub trait MovementDirective {
    fn priority(&self) -> i32;

    fn get_move_target(&self, self_object: &GameObject) -> Option<Vector3>;

    fn get_arrival_distance(&self) -> f32;

    fn suppress_combat(&self) -> bool;

    fn allows_combat_target(&self, _self_object: &GameObject, _target: &GameObject) -> bool {
        false
    }
}
