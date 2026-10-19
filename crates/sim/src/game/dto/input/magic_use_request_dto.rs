use serde::{Deserialize, Serialize};

use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::lenient::null_default;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagicUseRequestDto {
    pub r#type: Option<String>,
    /// The `magics.id` of the single card the player cast.
    #[serde(default, deserialize_with = "null_default")]
    pub magic_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub id: i32,
    #[serde(
        default,
        deserialize_with = "crate::game::dto::lenient::option_vector3"
    )]
    pub position: Option<Vector3>,
}
