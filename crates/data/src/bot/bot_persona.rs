use crate::error::{DataError, DataResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotTier {
    Hospitality,
    Intro,
    Beginner,
    Intermediate,
    Advanced,
    Elite,
}

impl BotTier {
    /// The Postgres `bot_tier` label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hospitality => "HOSPITALITY",
            Self::Intro => "INTRO",
            Self::Beginner => "BEGINNER",
            Self::Intermediate => "INTERMEDIATE",
            Self::Advanced => "ADVANCED",
            Self::Elite => "ELITE",
        }
    }

    pub fn parse(value: &str) -> DataResult<Self> {
        Ok(match value {
            "HOSPITALITY" => Self::Hospitality,
            "INTRO" => Self::Intro,
            "BEGINNER" => Self::Beginner,
            "INTERMEDIATE" => Self::Intermediate,
            "ADVANCED" => Self::Advanced,
            "ELITE" => Self::Elite,
            other => {
                return Err(DataError::InvalidArgument(format!(
                    "No enum constant BotTier.{other}"
                )));
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotTemperament {
    Warm,
    Smug,
    Timid,
    Stoic,
}

impl BotTemperament {
    /// The Postgres `bot_temperament` label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warm => "WARM",
            Self::Smug => "SMUG",
            Self::Timid => "TIMID",
            Self::Stoic => "STOIC",
        }
    }

    pub fn parse(value: &str) -> DataResult<Self> {
        Ok(match value {
            "WARM" => Self::Warm,
            "SMUG" => Self::Smug,
            "TIMID" => Self::Timid,
            "STOIC" => Self::Stoic,
            other => {
                return Err(DataError::InvalidArgument(format!(
                    "No enum constant BotTemperament.{other}"
                )));
            }
        })
    }
}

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
}

impl BotPersona {
    /// `BotPersona.DEFAULT`: used when a bot has no row of its own.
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
        }
    }

    pub fn normalized_reaction_interval_frames(&self) -> i32 {
        self.reaction_interval_frames.max(1)
    }

    pub fn normalized_thinking_time_ms(&self) -> i32 {
        self.thinking_time_ms.max(0)
    }

    /// Negative values are meaningful: the sign chooses which direction of the matchup the bot
    /// is scoring. Only the hospitality bot uses the negative half.
    pub fn normalized_counter_aggression(&self) -> f64 {
        self.counter_aggression.clamp(-1.0, 1.0)
    }
}

/// Java `BotPersonaRequestDto`. `enabled` and `hospitality` are nullable on the wire.
#[derive(Debug, Clone, PartialEq)]
pub struct BotPersonaRequest {
    pub user_id: i64,
    pub name: String,
    pub tier: BotTier,
    pub thinking_time_ms: i32,
    pub reaction_interval_frames: i32,
    pub counter_aggression: f64,
    pub enabled: Option<bool>,
    pub hospitality: Option<bool>,
    pub temperament: Option<BotTemperament>,
}

/// `BotParticipant.isBot`
pub fn is_bot(participant_id: i64) -> bool {
    participant_id < 0
}

/// `BotParticipant.requireBotUserId`
pub fn require_bot_user_id(user_id: i64) -> DataResult<()> {
    if is_bot(user_id) {
        Ok(())
    } else {
        Err(DataError::InvalidArgument(format!(
            "Bot user ID must be negative: {user_id}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_labels_round_trip() {
        for tier in [
            BotTier::Hospitality,
            BotTier::Intro,
            BotTier::Beginner,
            BotTier::Intermediate,
            BotTier::Advanced,
            BotTier::Elite,
        ] {
            assert_eq!(BotTier::parse(tier.as_str()).unwrap(), tier);
        }
        for temperament in [
            BotTemperament::Warm,
            BotTemperament::Smug,
            BotTemperament::Timid,
            BotTemperament::Stoic,
        ] {
            assert_eq!(
                BotTemperament::parse(temperament.as_str()).unwrap(),
                temperament
            );
        }
        assert!(BotTier::parse("nope").is_err());
    }

    #[test]
    fn bot_ids_are_negative() {
        assert!(require_bot_user_id(-3).is_ok());
        assert!(require_bot_user_id(0).is_err());
        assert!(require_bot_user_id(7).is_err());
    }
}
