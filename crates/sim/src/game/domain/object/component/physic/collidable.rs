//! Port of `J/game/domain/object/component/physic/Collidable.java`.

use crate::game::domain::object::game_object::GameObjectRef;

/// A component that reacts to collisions. `PhysicSystem` finds it with
/// `get_components::<dyn Collidable>()`, so the component lists it in
/// `component_interfaces!(Collidable)`.
pub trait Collidable {
    /// Called when the two objects belong to different masters, excluding map walls,
    /// so an object never damages or debuffs its own side or attacks a boundary.
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef);

    /// Called for every collision, friendly ones included. Reactions that must also
    /// fire on allied objects, such as overcharging one's own lightning summons,
    /// belong here.
    fn on_collision(&self, _other_object: &GameObjectRef) {}
}
