//! Administrator playground enabled by default; false disables its routes and simulation.

use crate::config::property_source::{ConfigError, PropertySource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaygroundProperties {
    pub enabled: bool,
}

impl PlaygroundProperties {
    pub fn from_source(source: &PropertySource) -> Result<PlaygroundProperties, ConfigError> {
        Ok(PlaygroundProperties {
            enabled: source.boolean(&["PLAYGROUND_ENABLED"], true)?,
        })
    }
}
