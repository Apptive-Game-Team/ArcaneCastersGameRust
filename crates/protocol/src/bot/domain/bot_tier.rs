use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BotTier {
    /// The tutorial opponent. Not a difficulty step below `Intro` but a different job: it plays to
    /// lose convincingly rather than to play badly.
    Hospitality,
    Intro,
    Beginner,
    Intermediate,
    Advanced,
    Elite,
}
