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
