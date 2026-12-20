use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GaugeCategory {
    #[serde(rename = "HP")]
    Hp,
    #[serde(rename = "TTL")]
    Ttl,
    #[serde(rename = "BATTERY")]
    Battery,
    #[serde(rename = "BUBBLE_LAYERS")]
    BubbleLayers,
    #[serde(rename = "PULL_CHARGES")]
    PullCharges,
}
