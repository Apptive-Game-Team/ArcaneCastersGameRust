use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InputResultCode {
    Success,
    FailInsufficientMana,
    FailLackOfCard,
    FailInvalidPlace,
    FailInvalidMagic,
    /// The match result is decided and the loop is only playing out its last second.
    FailGameEnded,
}
