//! Wire enums and values shared by several DTO families.
//!
//! TODO(sim-core): `Master` and `Vector3` also exist in `ac-sim` (`game::dto::Master`,
//! `game::domain::object::Vector3`). The coordinator unifies them after integration; the wire
//! shape is identical.

use serde::{Deserialize, Serialize};

/// `game.dto.Master`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Master {
    LeftPlayer,
    RightPlayer,
    None,
}

/// Jackson output of `domain.object.Vector3`. A missing coordinate reads as 0 like a Java float.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vector3 {
    #[serde(default, deserialize_with = "null_default")]
    pub x: f32,
    #[serde(default, deserialize_with = "null_default")]
    pub y: f32,
    #[serde(default, deserialize_with = "null_default")]
    pub z: f32,
}

/// `game.domain.map.GameMap`, sent as `mapType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum GameMap {
    Grassland,
    River,
    Fortress,
    Gate,
    Forest,
}

/// `game.domain.SessionType`, spelled exactly like the Java constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionType {
    #[serde(rename = "PVP")]
    Pvp,
    Practice,
    #[serde(rename = "PVE")]
    Pve,
    Playground,
}

/// Jackson reads an explicit `null` into a primitive as the zero value.
pub fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}
