//! Deserialization helpers that match Jackson's defaults: an explicit `null` for a primitive
//! field becomes the zero value instead of an error.

use serde::{Deserialize, Deserializer};

pub fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Jackson reads a `Vector3` whose coordinates are `null` or missing as zeros (they are
/// primitive floats); `Vector3` itself deserializes strictly, so inbound DTOs go through this.
#[derive(Deserialize)]
struct LenientVector3 {
    #[serde(default, deserialize_with = "null_default")]
    x: f32,
    #[serde(default, deserialize_with = "null_default")]
    y: f32,
    #[serde(default, deserialize_with = "null_default")]
    z: f32,
}

/// For an `Option<Vector3>` field: `null` or absent is `None`, a present object reads its
/// coordinates leniently.
pub fn option_vector3<'de, D>(
    deserializer: D,
) -> Result<Option<crate::game::domain::object::vector3::Vector3>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<LenientVector3>::deserialize(deserializer)?
        .map(|v| crate::game::domain::object::vector3::Vector3::new(v.x, v.y, v.z)))
}
