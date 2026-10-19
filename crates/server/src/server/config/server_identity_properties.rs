//! Identity and capacity settings this game server publishes to the shared `servers` table so
//! the lobby can route players to it, plus the `server.*` keys around them in
//! `application.yml` (listen port, heartbeat interval).
//!
//! `internal_base_url` is separate from `protocol`, `domain` and `external_port`: those three
//! are the public, client-facing address, while `internal_base_url` is the scheme/host/port
//! other services on the same docker network can reach this process at directly, e.g.
//! `http://ac-game-blue:8080`. It carries no trailing slash; blank means this process has not
//! reported one.

use crate::config::property_source::{ConfigError, PropertySource};
use crate::config::strip_trailing_slashes;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerIdentityProperties {
    /// `server.port`, the public app port.
    pub port: u16,
    pub protocol: Option<String>,
    pub domain: Option<String>,
    pub external_port: Option<i32>,
    pub heartbeat_interval_ms: u64,
    pub max_sessions: i32,
    pub internal_base_url: String,
}

impl ServerIdentityProperties {
    pub fn from_source(source: &PropertySource) -> Result<ServerIdentityProperties, ConfigError> {
        Ok(ServerIdentityProperties {
            port: source.parsed(&["PORT"], 7777)?,
            protocol: source.string("PROTOCOL"),
            domain: source.string("DOMAIN"),
            external_port: source.optional_parsed("EXTERNAL_PORT")?,
            heartbeat_interval_ms: source.parsed(&["HEARTBEAT_INTERVAL_MS"], 10_000)?,
            max_sessions: source.parsed(&["MAX_SESSIONS"], 100)?,
            internal_base_url: strip_trailing_slashes(
                source.get("INTERNAL_BASE_URL").unwrap_or(""),
            ),
        })
    }

    /// `ServerUrlProvider.getServerUrl`: `protocol://domain:externalPort`. Java fails to boot
    /// without these three; here a missing part renders as `null`, the way Java's
    /// `String.format` prints a null.
    pub fn server_url(&self) -> String {
        format!(
            "{}://{}:{}",
            self.protocol.as_deref().unwrap_or("null"),
            self.domain.as_deref().unwrap_or("null"),
            self.external_port
                .map(|port| port.to_string())
                .unwrap_or_else(|| "null".to_string())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_public_url() {
        let properties = ServerIdentityProperties::from_source(&PropertySource::from_pairs(&[
            ("PROTOCOL", "https"),
            ("DOMAIN", "game.example"),
            ("EXTERNAL_PORT", "443"),
            ("INTERNAL_BASE_URL", "http://ac-game-blue:8080/"),
        ]))
        .unwrap();
        assert_eq!(properties.port, 7777);
        assert_eq!(properties.heartbeat_interval_ms, 10_000);
        assert_eq!(properties.max_sessions, 100);
        assert_eq!(properties.internal_base_url, "http://ac-game-blue:8080");
        assert_eq!(properties.server_url(), "https://game.example:443");
    }
}
