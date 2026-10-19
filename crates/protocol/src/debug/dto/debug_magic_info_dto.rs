use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugMagicInfoDto {
    pub id: Option<i64>,
    pub name: Option<String>,
}
