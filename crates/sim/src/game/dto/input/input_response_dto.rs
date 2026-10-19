use serde::{Deserialize, Serialize};

use super::input_result_code::InputResultCode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputResponseDto {
    pub r#type: String,
    pub message: String,
    pub valid: bool,
    pub result_code: InputResultCode,
    pub updated_mana: i32,
    pub id: i32,
    pub magic_id: i64,
}

impl InputResponseDto {
    /// Message is derived from `valid`, like the five-argument Java constructor.
    pub fn new(
        valid: bool,
        result_code: InputResultCode,
        updated_mana: i32,
        id: i32,
        magic_id: i64,
    ) -> Self {
        let message = if valid {
            "magic use is valid"
        } else {
            "magic use is not valid"
        };
        Self::with_message(
            message.to_string(),
            valid,
            result_code,
            updated_mana,
            id,
            magic_id,
        )
    }

    pub fn with_message(
        message: String,
        valid: bool,
        result_code: InputResultCode,
        updated_mana: i32,
        id: i32,
        magic_id: i64,
    ) -> Self {
        Self {
            r#type: "magicValid".to_string(),
            message,
            valid,
            result_code,
            updated_mana,
            id,
            magic_id,
        }
    }
}
