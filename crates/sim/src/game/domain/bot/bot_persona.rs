//! Sim-side copy of `J/bot/domain/BotPersona.java`, `BotTier.java` and `BotTemperament.java`.
//!
//! `ac-sim` must not depend on `ac-data`, so these mirror
//! `crates/data/src/bot/bot_persona.rs` field for field. The mapping is one to one and done by
//! the server crate when it builds a `BotAgent`:
//!
//! | `ac_data::bot::bot_persona` | `ac_sim::...::bot_persona` |
//! |---|---|
//! | `BotTier::{Hospitality, Intro, Beginner, Intermediate, Advanced, Elite}` | same variant names |
//! | `BotTemperament::{Warm, Smug, Timid, Stoic}` | same variant names |
//! | `BotBrainType::{Rule, Jev, Openrouter}` | same variant names |
//! | `BotPersona { user_id, name, tier, thinking_time_ms, reaction_interval_frames, counter_aggression, enabled, hospitality, temperament, brain_type, llm_model }` | same field names and types |

/// `GameLoop.LEGACY_TICK_RATE`: `reaction_interval_frames` is stored in frames of this rate.
pub const LEGACY_TICK_RATE: i32 = 20;

/// `GameLoop.LEGACY_FRAME_SECONDS`.
pub const LEGACY_FRAME_SECONDS: f32 = 1.0 / LEGACY_TICK_RATE as f32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BotTier {
    /// The tutorial opponent. Not a difficulty step below `Intro` but a different job: it plays
    /// to lose convincingly rather than to play badly.
    Hospitality,
    Intro,
    Beginner,
    Intermediate,
    Advanced,
    Elite,
}

impl BotTier {
    /// `BotTier.values()`, in declaration order.
    pub const ALL: [BotTier; 6] = [
        BotTier::Hospitality,
        BotTier::Intro,
        BotTier::Beginner,
        BotTier::Intermediate,
        BotTier::Advanced,
        BotTier::Elite,
    ];
}

/// How a bot behaves on the emote channel. The database stores only the name; which emote each
/// situation produces, and how often the bot bothers at all, is the table in
/// `BotEmoteDirector`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

impl BotTemperament {
    /// `BotTemperament.values()`, in declaration order.
    pub const ALL: [BotTemperament; 4] = [
        BotTemperament::Warm,
        BotTemperament::Smug,
        BotTemperament::Timid,
        BotTemperament::Stoic,
    ];
}

/// Port of `J/bot/domain/BotBrainType.java`: which decision maker plays a bot persona.
///
/// `Rule` is the rule-based `BotBrain`. `Jev` and `Openrouter` ask that provider which magic in
/// hand to cast and where, and fall back to the rule brain when the provider cannot answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BotBrainType {
    Rule,
    Jev,
    Openrouter,
}

impl BotBrainType {
    /// `BotBrainType.values()`, in declaration order.
    pub const ALL: [BotBrainType; 3] = [
        BotBrainType::Rule,
        BotBrainType::Jev,
        BotBrainType::Openrouter,
    ];

    /// `name()`: the stored column value, and the `llm_api_keys.provider` value.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rule => "RULE",
            Self::Jev => "JEV",
            Self::Openrouter => "OPENROUTER",
        }
    }

    /// Reads the stored column. A blank or unknown value plays as `Rule`, so a row written by a
    /// newer admin build never stops a bot from playing.
    pub fn from_database(value: Option<&str>) -> Self {
        let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
            return Self::Rule;
        };
        let upper = value.to_ascii_uppercase();
        Self::ALL
            .into_iter()
            .find(|brain_type| brain_type.name() == upper)
            .unwrap_or(Self::Rule)
    }

    pub fn uses_llm(self) -> bool {
        self != Self::Rule
    }
}

impl std::fmt::Display for BotBrainType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Longest model name the `llm_model` column holds.
pub const LLM_MODEL_MAX_LENGTH: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct BotPersona {
    pub user_id: i64,
    pub name: String,
    pub tier: BotTier,
    pub thinking_time_ms: i32,
    pub reaction_interval_frames: i32,
    pub counter_aggression: f64,
    pub enabled: bool,
    pub hospitality: bool,
    pub temperament: BotTemperament,
    pub brain_type: BotBrainType,
    pub llm_model: Option<String>,
}

impl BotPersona {
    /// `BotPersona.DEFAULT`.
    pub fn default_persona() -> Self {
        Self {
            user_id: 0,
            name: "Default Bot".to_string(),
            tier: BotTier::Beginner,
            thinking_time_ms: 250,
            reaction_interval_frames: 8,
            counter_aggression: 0.25,
            enabled: true,
            hospitality: false,
            temperament: BotTemperament::Warm,
            brain_type: BotBrainType::Rule,
            llm_model: None,
        }
    }

    /// A missing brain type plays as the rule brain, matching the column default.
    pub fn normalized_brain_type(&self) -> BotBrainType {
        self.brain_type
    }

    /// The model name, trimmed; blank means the provider default and comes back as `None`.
    pub fn normalized_llm_model(&self) -> Option<String> {
        normalize_llm_model(self.llm_model.as_deref())
    }

    pub fn normalized_temperament(&self) -> BotTemperament {
        self.temperament
    }

    pub fn normalized_reaction_interval_frames(&self) -> i32 {
        self.reaction_interval_frames.max(1)
    }

    /// How often the bot looks at the board, in seconds. `reaction_interval_frames` is stored in
    /// 20-FPS frames, so the same persona reacts at the same pace whatever the session's tick
    /// rate.
    pub fn reaction_interval_seconds(&self) -> f32 {
        self.normalized_reaction_interval_frames() as f32 * LEGACY_FRAME_SECONDS
    }

    pub fn normalized_thinking_time_ms(&self) -> i32 {
        self.thinking_time_ms.max(0)
    }

    /// Negative values are meaningful, not a mistake to clamp away. The sign chooses which
    /// direction of the matchup the bot is scoring: a positive persona prefers the play that
    /// beats what is on the field, a negative one prefers the play that field answers best. Only
    /// the hospitality bot uses the negative half.
    pub fn normalized_counter_aggression(&self) -> f64 {
        self.counter_aggression.clamp(-1.0, 1.0)
    }
}

/// `BotPersona.normalizeLlmModel`.
pub fn normalize_llm_model(llm_model: Option<&str>) -> Option<String> {
    llm_model
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brain_type_reads_blank_and_unknown_values_as_rule() {
        assert_eq!(BotBrainType::from_database(None), BotBrainType::Rule);
        assert_eq!(BotBrainType::from_database(Some("  ")), BotBrainType::Rule);
        assert_eq!(BotBrainType::from_database(Some("GPT")), BotBrainType::Rule);
        assert_eq!(
            BotBrainType::from_database(Some(" jev ")),
            BotBrainType::Jev
        );
        assert_eq!(
            BotBrainType::from_database(Some("OPENROUTER")),
            BotBrainType::Openrouter
        );
        assert!(!BotBrainType::Rule.uses_llm());
        assert!(BotBrainType::Jev.uses_llm());
    }

    #[test]
    fn llm_model_is_trimmed_and_blank_is_none() {
        assert_eq!(normalize_llm_model(None), None);
        assert_eq!(normalize_llm_model(Some("   ")), None);
        assert_eq!(
            normalize_llm_model(Some(" openai/gpt-4o ")),
            Some("openai/gpt-4o".to_string())
        );
    }
}
