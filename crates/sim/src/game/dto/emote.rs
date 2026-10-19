use serde::{Deserialize, Serialize};

/// The fixed set of expressions a player can send to the other side and to spectators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Emote {
    Laugh,
    Greet,
    Taunt,
    Cry,
    Surprised,
}

impl Emote {
    /// Resolves a raw name the way `Emote.valueOf` does: exact, case sensitive.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Laugh" => Some(Self::Laugh),
            "Greet" => Some(Self::Greet),
            "Taunt" => Some(Self::Taunt),
            "Cry" => Some(Self::Cry),
            "Surprised" => Some(Self::Surprised),
            _ => None,
        }
    }
}
