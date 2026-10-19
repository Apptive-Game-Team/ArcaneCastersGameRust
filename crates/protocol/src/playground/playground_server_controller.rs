//! Request body of `PlaygroundServerController` (`POST /api/server/playgrounds`).

use serde::{Deserialize, Serialize};

use crate::common::null_default;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Create {
    #[serde(default, deserialize_with = "null_default")]
    pub owner_id: i64,
}
