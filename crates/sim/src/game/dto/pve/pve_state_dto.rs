use serde::{Deserialize, Serialize};

/// The current value of one PVE state channel, sent to both users when it changes and again to
/// the asking user on every `pveSync`. `seq` is one counter for the whole match, raised by 1 on
/// every change of any channel, so a client applies a value only when its seq is greater than the
/// last one it applied for that channel. A `None` value means the channel's default (for `bgm`,
/// the battle scene's default track).
///
/// Port of `J/game/dto/pve/PveStateDto.java`. Java's record serializes `value: null` explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PveStateDto {
    pub r#type: String,
    pub channel: String,
    pub value: Option<String>,
    pub seq: i32,
}

impl PveStateDto {
    pub const TYPE: &'static str = "pveState";

    pub fn new(channel: &str, value: Option<&str>, seq: i32) -> Self {
        Self {
            r#type: Self::TYPE.to_string(),
            channel: channel.to_string(),
            value: value.map(str::to_string),
            seq,
        }
    }
}
