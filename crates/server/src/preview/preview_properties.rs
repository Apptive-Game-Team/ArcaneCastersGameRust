//! Magic preview recording limits (`preview.*`). Not in `application.yml`, so only relaxed
//! binding of `PREVIEW_MAXOBJECTS` / `PREVIEW_MAX_OBJECTS` and friends can set them.

use crate::config::property_source::{ConfigError, PropertySource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewProperties {
    pub max_objects: i32,
    pub max_ticks: i32,
    pub max_clip_bytes: i32,
}

impl PreviewProperties {
    pub fn from_source(source: &PropertySource) -> Result<PreviewProperties, ConfigError> {
        let positive_or = |value: i32, fallback: i32| if value > 0 { value } else { fallback };
        Ok(PreviewProperties {
            max_objects: positive_or(
                source.parsed(&["PREVIEW_MAXOBJECTS", "PREVIEW_MAX_OBJECTS"], 0)?,
                512,
            ),
            max_ticks: positive_or(
                source.parsed(&["PREVIEW_MAXTICKS", "PREVIEW_MAX_TICKS"], 0)?,
                600,
            ),
            max_clip_bytes: positive_or(
                source.parsed(&["PREVIEW_MAXCLIPBYTES", "PREVIEW_MAX_CLIP_BYTES"], 0)?,
                4 * 1024 * 1024,
            ),
        })
    }
}
