/// Java `ServerIdentityProperties`: the identity and capacity this game server publishes to the
/// shared `servers` table.
///
/// `internal_base_url` is the scheme, host and port other services on the same docker network
/// reach this process at; it carries no trailing slash, and blank means not reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerIdentity {
    pub protocol: String,
    pub domain: String,
    pub external_port: i32,
    pub max_sessions: i32,
    pub internal_base_url: Option<String>,
}

impl ServerIdentity {
    pub fn new(
        protocol: impl Into<String>,
        domain: impl Into<String>,
        external_port: i32,
        max_sessions: i32,
        internal_base_url: Option<String>,
    ) -> Self {
        Self {
            protocol: protocol.into(),
            domain: domain.into(),
            external_port,
            max_sessions,
            internal_base_url: internal_base_url.map(|url| strip_trailing_slashes(&url)),
        }
    }

    /// Blank has to become NULL rather than an empty string.
    pub fn internal_base_url_or_null(&self) -> Option<&str> {
        self.internal_base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
    }
}

pub fn strip_trailing_slashes(value: &str) -> String {
    let mut trimmed = value.trim();
    while let Some(stripped) = trimmed.strip_suffix('/') {
        trimmed = stripped;
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_slashes_and_blank_becomes_null() {
        let identity =
            ServerIdentity::new("http", "d", 1, 100, Some(" http://ac-game:8080// ".into()));
        assert_eq!(
            identity.internal_base_url_or_null(),
            Some("http://ac-game:8080")
        );
        let blank = ServerIdentity::new("http", "d", 1, 100, Some("  ".into()));
        assert_eq!(blank.internal_base_url_or_null(), None);
        let none = ServerIdentity::new("http", "d", 1, 100, None);
        assert_eq!(none.internal_base_url_or_null(), None);
    }
}
