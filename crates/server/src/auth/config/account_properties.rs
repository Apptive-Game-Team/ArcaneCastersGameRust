//! Where this server reaches the account server that mints and signs its JWTs.
//!
//! This server never mints a JWT itself; it only verifies the ones account issues, by fetching
//! account's JSON Web Key Set. Keeping the key material on account alone means a key rotation
//! ends there instead of requiring every game server container to be updated and restarted.

use crate::config::property_source::PropertySource;
use crate::config::strip_trailing_slashes;

const JWKS_PATH: &str = "/.well-known/jwks";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountProperties {
    pub url: Option<String>,
}

impl AccountProperties {
    pub fn new(url: Option<&str>) -> AccountProperties {
        AccountProperties {
            url: url.map(strip_trailing_slashes),
        }
    }

    pub fn from_source(source: &PropertySource) -> AccountProperties {
        AccountProperties::new(source.get("ACCOUNT_SERVER_URL"))
    }

    /// The JSON Web Key Set endpoint the JWT decoder fetches (and caches) to verify JWTs signed
    /// by account. `None` when `ACCOUNT_SERVER_URL` is unset.
    pub fn jwks_uri(&self) -> Option<String> {
        self.url.as_ref().map(|url| format!("{url}{JWKS_PATH}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwks_uri_is_built_from_the_account_url_without_doubled_slashes() {
        let properties = AccountProperties::new(Some("http://account-server:8080/"));
        assert_eq!(
            properties.jwks_uri().as_deref(),
            Some("http://account-server:8080/.well-known/jwks")
        );
        assert_eq!(AccountProperties::new(None).jwks_uri(), None);
    }
}
