use serde::{Deserialize, Serialize};

use super::gauge_category::GaugeCategory;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GaugeDto {
    pub value: f32,
    pub max_value: f32,
    pub category: GaugeCategory,
}
