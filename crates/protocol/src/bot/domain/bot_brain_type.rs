use serde::{Deserialize, Serialize};

/// Which decision maker plays a bot persona. The database stores only the name.
///
/// `Rule` is the rule-based brain. `Jev` and `Openrouter` ask that provider which magic in hand
/// to cast and where, and fall back to the rule brain when the provider cannot answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BotBrainType {
    Rule,
    Jev,
    Openrouter,
}
