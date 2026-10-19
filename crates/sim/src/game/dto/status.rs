use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Status {
    Idle,
    Initializing,
    Move,
    Attack,
    Destroyed,
    Damaged,
    Hindered,
    /// Lethally damaged but not removed yet (aerial mobs falling to the ground).
    Dying,
    Deploying,
    Deployed,
    Recovering,
}
