//! Port of `J/game/domain/SessionType.java`.

use serde::{Deserialize, Serialize};

#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionType {
    PVP,
    Practice,
    PVE,
    Playground,
}
