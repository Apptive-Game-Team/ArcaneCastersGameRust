use serde::{Deserialize, Serialize};

use super::card_aim_request_dto::CardAimRequestDto;
use super::emote_request_dto::EmoteRequestDto;
use super::magic_use_request_dto::MagicUseRequestDto;
use super::pve_sync_request_dto::PveSyncRequestDto;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::lenient::null_default;

/// Mirrors `IllegalArgumentException` from the `to*` conversions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputTypeMismatch {
    pub expected: &'static str,
}

impl std::fmt::Display for InputTypeMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "InputRequestDto type is not {}", self.expected)
    }
}

impl std::error::Error for InputTypeMismatch {}

/// The one inbound shape every client message deserializes into; `type` picks the meaning.
/// Unknown fields are ignored and missing ones default, like Jackson with Spring's settings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputRequestDto {
    pub r#type: Option<String>,
    /// `magics.id` of the one card this message is about.
    #[serde(default, deserialize_with = "null_default")]
    pub magic_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub id: i32,
    #[serde(
        default,
        deserialize_with = "crate::game::dto::lenient::option_vector3"
    )]
    pub position: Option<Vector3>,
    /// The raw emote name; `Emote::from_name` validates it.
    pub emote: Option<String>,
    #[serde(
        default,
        deserialize_with = "null_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub hovering: bool,
    /// pveSync: the highest script event seq the client has received, 0 when none.
    #[serde(default, deserialize_with = "null_default")]
    pub last_event_seq: i32,
}

impl InputRequestDto {
    fn type_is(&self, expected: &str) -> bool {
        self.r#type.as_deref() == Some(expected)
    }

    pub fn to_magic_use(&self) -> Result<MagicUseRequestDto, InputTypeMismatch> {
        if !self.type_is("useMagic") {
            return Err(InputTypeMismatch {
                expected: "'useMagic'",
            });
        }
        Ok(MagicUseRequestDto {
            r#type: Some("useMagic".to_string()),
            magic_id: self.magic_id,
            id: self.id,
            position: self.position,
        })
    }

    pub fn to_card_aim(&self) -> Result<CardAimRequestDto, InputTypeMismatch> {
        if !self.type_is("selectCard") && !self.type_is("unselectCard") {
            return Err(InputTypeMismatch {
                expected: "'selectCard' or 'unselectCard'",
            });
        }
        Ok(CardAimRequestDto {
            r#type: self.r#type.clone().unwrap_or_default(),
            magic_id: self.magic_id,
            id: self.id,
        })
    }

    pub fn to_emote(&self) -> Result<EmoteRequestDto, InputTypeMismatch> {
        if !self.type_is("emote") {
            return Err(InputTypeMismatch {
                expected: "'emote'",
            });
        }
        Ok(EmoteRequestDto {
            r#type: "emote".to_string(),
            emote: self.emote.clone(),
        })
    }

    pub fn to_pve_sync(&self) -> Result<PveSyncRequestDto, InputTypeMismatch> {
        if !self.type_is("pveSync") {
            return Err(InputTypeMismatch {
                expected: "'pveSync'",
            });
        }
        Ok(PveSyncRequestDto {
            r#type: "pveSync".to_string(),
            last_event_seq: self.last_event_seq,
        })
    }
}
