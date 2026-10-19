//! Request bodies of `PlaygroundController` (`/api/dev/playgrounds`).

use serde::{Deserialize, Serialize};

use crate::common::{Master, Vector3, null_default};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cast {
    #[serde(default, deserialize_with = "null_default")]
    pub magic_id: i64,
    pub master: Option<Master>,
    pub position: Option<Vector3>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clear {
    pub master: Option<Master>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Immunity {
    pub master: Option<Master>,
    #[serde(default, deserialize_with = "null_default")]
    pub enabled: bool,
}
