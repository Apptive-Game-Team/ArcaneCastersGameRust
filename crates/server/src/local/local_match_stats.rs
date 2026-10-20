//! Port of `J/local/LocalMatchStats.java`.

use serde::Serialize;

/// The `matchStats` line: how close the loop came to the tick rate the client asked for. The
/// client raises or lowers the next match's tick rate from `p10Fps`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMatchStats {
    #[serde(rename = "type")]
    pub message_type: &'static str,
    pub session_id: String,
    pub target_tick_rate: i32,
    pub mean_fps: f64,
    pub p10_fps: f64,
}

impl LocalMatchStats {
    pub fn new(session_id: String, target_tick_rate: i32, mean_fps: f64, p10_fps: f64) -> Self {
        Self {
            message_type: "matchStats",
            session_id,
            target_tick_rate,
            mean_fps,
            p10_fps,
        }
    }
}
