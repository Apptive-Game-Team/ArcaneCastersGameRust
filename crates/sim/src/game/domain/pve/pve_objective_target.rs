//! Port of `J/game/domain/pve/PveObjectiveTarget.java`.

use crate::game::domain::object::game_object::GameObject;

/// A component (a boss's `PVEBossMob`, for instance) that can say its object already crossed its
/// own end state. Found with `get_components::<dyn PveObjectiveTarget>()`; the component lists it
/// in `component_interfaces!`.
pub trait PveObjectiveTarget {
    fn is_terminal(&self) -> bool;
}

/// An object counts as terminal once it is fully removed from the world, or once one of its
/// components says it already crossed its own end state. `None` is Java's `null`.
pub fn is_terminal(game_object: Option<&GameObject>) -> bool {
    let Some(game_object) = game_object else {
        return true;
    };
    if game_object.is_destroyed() {
        return true;
    }
    game_object
        .get_components::<dyn PveObjectiveTarget>()
        .iter()
        .any(|target| target.is_terminal())
}
