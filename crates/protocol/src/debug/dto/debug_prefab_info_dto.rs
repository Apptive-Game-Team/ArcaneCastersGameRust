use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugPrefabInfoDto {
    pub id: Option<String>,
    pub name: Option<String>,
}
