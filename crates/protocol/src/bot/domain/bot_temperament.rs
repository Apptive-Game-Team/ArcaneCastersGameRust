use serde::{Deserialize, Serialize};

/// How a bot behaves on the emote channel. The database stores only the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BotTemperament {
    /// Friendly. Greets, laughs when ahead, is startled when behind, and never taunts.
    Warm,
    /// Taunts when ahead and rarely lets a lead pass without saying so.
    Smug,
    /// Cries when behind and is startled easily.
    Timid,
    /// Greets occasionally and otherwise says nothing.
    Stoic,
}
