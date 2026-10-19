use serde::{Deserialize, Serialize};

use crate::game::dto::lenient::null_default;
use crate::game::dto::wire::WireVector3;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagicUseRequestDto {
    pub r#type: Option<String>,
    /// The `magics.id` of the single card the player cast.
    #[serde(default, deserialize_with = "null_default")]
    pub magic_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub id: i32,
    pub position: Option<WireVector3>,
}
