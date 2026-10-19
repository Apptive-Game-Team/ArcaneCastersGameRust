//! Every payload the server sends to `/game/{sessionId}/frameInfos/{userId}`. Java passes an
//! `Object` to `SimpMessagingTemplate.convertAndSend` and lets Jackson serialize it; the port
//! names the possible payloads so the session object can hand them to a
//! [`FrameSink`](crate::game::domain::session_object::FrameSink) without the simulation depending
//! on a JSON library.
//!
//! The enum is untagged: each variant serializes exactly as its DTO does, so the JSON on the wire
//! is the DTO's own (`{"type":"frame",...}`, or no `type` at all for a PVE script event).

use serde::Serialize;

use super::bot::bot_thought_info_dto::BotThoughtInfoDto;
use super::frame::emote_frame_dto::EmoteFrameDto;
use super::frame::frame_info_dto::FrameInfoDto;
use super::input::input_response_dto::InputResponseDto;
use super::pve::pve_objective_dto::PveObjectiveDto;
use super::pve::pve_script_event_dto::PveScriptEventDto;
use super::pve::pve_state_dto::PveStateDto;
use super::result::result_dto::ResultDto;
use super::sync::sync_info_dto::SyncInfoDto;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum FrameMessage<'a> {
    Frame(&'a FrameInfoDto),
    Sync(&'a SyncInfoDto),
    MagicValid(&'a InputResponseDto),
    Result(&'a ResultDto),
    Emote(&'a EmoteFrameDto),
    BotThought(&'a BotThoughtInfoDto),
    PveObjective(&'a PveObjectiveDto),
    PveScriptEvent(&'a PveScriptEventDto),
    PveState(&'a PveStateDto),
    PlaygroundEnded(&'a PlaygroundEndedDto),
}

/// `PlaygroundLoop.EndMessage(type, reason)`: the last message a playground's owner gets before
/// the loop closes. Java keeps it as a private record of the server's `PlaygroundLoop`; it sits
/// here because the frame sink only takes [`FrameMessage`] payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlaygroundEndedDto {
    pub r#type: String,
    pub reason: String,
}

impl PlaygroundEndedDto {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            r#type: "playgroundEnded".to_string(),
            reason: reason.into(),
        }
    }
}

impl FrameMessage<'_> {
    /// The `type` field of the payload, or `None` for the one payload that has none (the PVE
    /// script event). For logs and tests.
    pub fn message_type(&self) -> Option<&str> {
        match self {
            FrameMessage::Frame(dto) => Some(&dto.r#type),
            FrameMessage::Sync(dto) => Some(&dto.r#type),
            FrameMessage::MagicValid(dto) => Some(&dto.r#type),
            FrameMessage::Result(dto) => Some(&dto.r#type),
            FrameMessage::Emote(dto) => Some(&dto.r#type),
            FrameMessage::BotThought(dto) => Some(&dto.r#type),
            FrameMessage::PveObjective(dto) => Some(&dto.r#type),
            FrameMessage::PveScriptEvent(_) => None,
            FrameMessage::PveState(dto) => Some(&dto.r#type),
            FrameMessage::PlaygroundEnded(dto) => Some(&dto.r#type),
        }
    }
}
