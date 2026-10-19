//! Port of `J/session/service/SessionCreationResult.java`.

use ac_sim::game::domain::map::game_map::GameMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCreationResult {
    pub attempt_id: String,
    pub session_id: String,
    pub ready: bool,
    /// The map of the session; `None` only for a repeated attempt whose session has already ended
    /// and left the registry.
    pub map_type: Option<GameMap>,
}
