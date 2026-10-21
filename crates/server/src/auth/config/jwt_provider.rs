//! Verifies JWTs minted by account and turns them into a [`PrincipalDetails`].
//!
//! The keys come from account's JSON Web Key Set, fetched and cached like Spring's
//! `NimbusJwtDecoder.withJwkSetUri`: RS256 only, a five minute cache, a refetch when a token
//! names a key id the cache does not hold (at most once per 30 seconds), and a 60 second clock
//! skew on `exp` and `nbf`. Issuer and audience are not checked, as in Java.

use std::sync::Arc;
use std::time::{Duration, Instant};

use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};

use crate::auth::config::account_properties::AccountProperties;
use crate::auth::domain::principal_details::PrincipalDetails;
use crate::local::local_token_jwt_decoder::LocalTokenJwtDecoder;

pub const JWT_PREFIX: &str = "Bearer ";

const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const REFETCH_MIN_INTERVAL: Duration = Duration::from_secs(30);
const CLOCK_SKEW_SECONDS: u64 = 60;
const JWKS_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum JwtError {
    #[error("ACCOUNT_SERVER_URL is not configured; no JSON Web Key Set to verify against")]
    NoJwkSetUri,
    #[error("Failed to fetch the JSON Web Key Set: {0}")]
    JwkSetFetch(String),
    #[error("No matching key found in the JSON Web Key Set")]
    NoMatchingKey,
    #[error("Malformed JWT: {0}")]
    Malformed(String),
    #[error("JWT verification failed: {0}")]
    Invalid(#[from] jsonwebtoken::errors::Error),
    #[error("JWT claim '{0}' is missing or has the wrong type")]
    Claim(&'static str),
    #[error("not the local server token")]
    NotLocalToken,
}

#[derive(Debug, Deserialize)]
struct JwkSet {
    #[serde(default)]
    keys: Vec<Jwk>,
}

#[derive(Debug, Deserialize)]
struct Jwk {
    kty: String,
    #[serde(default)]
    kid: Option<String>,
    #[serde(default, rename = "use")]
    usage: Option<String>,
    #[serde(default)]
    alg: Option<String>,
    #[serde(default)]
    n: Option<String>,
    #[serde(default)]
    e: Option<String>,
}

struct CachedKey {
    kid: Option<String>,
    key: DecodingKey,
}

#[derive(Default)]
struct KeyCache {
    keys: Vec<CachedKey>,
    fetched_at: Option<Instant>,
}

impl KeyCache {
    fn find(&self, kid: Option<&str>) -> Vec<DecodingKey> {
        self.keys
            .iter()
            .filter(|cached| match kid {
                Some(kid) => cached.kid.as_deref() == Some(kid),
                None => true,
            })
            .map(|cached| cached.key.clone())
            .collect()
    }

    fn is_fresh(&self) -> bool {
        self.fetched_at
            .is_some_and(|fetched_at| fetched_at.elapsed() < CACHE_TTL)
    }

    fn may_refetch(&self) -> bool {
        self.fetched_at
            .is_none_or(|fetched_at| fetched_at.elapsed() >= REFETCH_MIN_INTERVAL)
    }
}

pub struct JwtProvider {
    jwks_uri: Option<String>,
    client: reqwest::Client,
    cache: RwLock<KeyCache>,
    refresh: Mutex<()>,
    // A locally hosted server accepts only its client's init token: see LocalTokenJwtDecoder.
    local_token: Option<Arc<LocalTokenJwtDecoder>>,
}

impl JwtProvider {
    pub fn new(account: &AccountProperties) -> JwtProvider {
        JwtProvider::with_jwks_uri(account.jwks_uri())
    }

    pub fn with_jwks_uri(jwks_uri: Option<String>) -> JwtProvider {
        let client = reqwest::Client::builder()
            .timeout(JWKS_REQUEST_TIMEOUT)
            .build()
            .unwrap_or_default();
        JwtProvider {
            jwks_uri,
            client,
            cache: RwLock::new(KeyCache::default()),
            refresh: Mutex::new(()),
            local_token: None,
        }
    }

    /// The provider of a locally hosted server: `decoder` is the only check, and no JSON Web Key
    /// Set is ever fetched.
    pub fn local(decoder: Arc<LocalTokenJwtDecoder>) -> JwtProvider {
        JwtProvider {
            local_token: Some(decoder),
            ..JwtProvider::with_jwks_uri(None)
        }
    }

    pub fn jwks_uri(&self) -> Option<&str> {
        self.jwks_uri.as_deref()
    }

    /// Verifies `token` and reads `scope` (space separated authorities) and `memberId`.
    pub async fn get_authentication(&self, token: &str) -> Result<PrincipalDetails, JwtError> {
        if let Some(local_token) = &self.local_token {
            return local_token.decode(token);
        }
        let header =
            jsonwebtoken::decode_header(token).map_err(|e| JwtError::Malformed(e.to_string()))?;
        if header.alg != Algorithm::RS256 {
            return Err(JwtError::Malformed(format!(
                "unsupported algorithm {:?}",
                header.alg
            )));
        }
        let keys = self.keys_for(header.kid.as_deref()).await?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.leeway = CLOCK_SKEW_SECONDS;
        validation.validate_nbf = true;
        validation.validate_aud = false;
        validation.required_spec_claims.clear();

        let mut last_error = None;
        for key in &keys {
            match jsonwebtoken::decode::<Value>(token, key, &validation) {
                Ok(data) => return principal_from_claims(&data.claims),
                Err(error) => last_error = Some(error),
            }
        }
        Err(last_error.map_or(JwtError::NoMatchingKey, JwtError::Invalid))
    }

    async fn keys_for(&self, kid: Option<&str>) -> Result<Vec<DecodingKey>, JwtError> {
        {
            let cache = self.cache.read().await;
            let keys = cache.find(kid);
            if cache.is_fresh() && !keys.is_empty() {
                return Ok(keys);
            }
        }

        let _guard = self.refresh.lock().await;
        // Another caller may have refreshed while this one waited.
        {
            let cache = self.cache.read().await;
            let keys = cache.find(kid);
            if cache.is_fresh() && !keys.is_empty() {
                return Ok(keys);
            }
            if cache.is_fresh() && !cache.may_refetch() {
                return Err(JwtError::NoMatchingKey);
            }
        }

        match self.fetch().await {
            Ok(keys) => {
                let mut cache = self.cache.write().await;
                cache.keys = keys;
                cache.fetched_at = Some(Instant::now());
                let found = cache.find(kid);
                if found.is_empty() {
                    Err(JwtError::NoMatchingKey)
                } else {
                    Ok(found)
                }
            }
            Err(error) => {
                // Keep verifying with what is cached when account is briefly unreachable.
                let cache = self.cache.read().await;
                let found = cache.find(kid);
                if found.is_empty() {
                    Err(error)
                } else {
                    tracing::warn!(
                        "[Auth] JSON Web Key Set refresh failed, using cached keys: {error}"
                    );
                    Ok(found)
                }
            }
        }
    }

    async fn fetch(&self) -> Result<Vec<CachedKey>, JwtError> {
        let uri = self.jwks_uri.as_deref().ok_or(JwtError::NoJwkSetUri)?;
        let response = self
            .client
            .get(uri)
            .send()
            .await
            .map_err(|e| JwtError::JwkSetFetch(e.to_string()))?;
        if !response.status().is_success() {
            return Err(JwtError::JwkSetFetch(format!(
                "status {}",
                response.status()
            )));
        }
        let set: JwkSet = response
            .json()
            .await
            .map_err(|e| JwtError::JwkSetFetch(e.to_string()))?;
        Ok(set
            .keys
            .into_iter()
            .filter(|jwk| jwk.kty == "RSA")
            .filter(|jwk| jwk.usage.as_deref().is_none_or(|usage| usage == "sig"))
            .filter(|jwk| jwk.alg.as_deref().is_none_or(|alg| alg == "RS256"))
            .filter_map(|jwk| {
                let key =
                    DecodingKey::from_rsa_components(jwk.n.as_deref()?, jwk.e.as_deref()?).ok()?;
                Some(CachedKey { kid: jwk.kid, key })
            })
            .collect())
    }
}

fn principal_from_claims(claims: &Value) -> Result<PrincipalDetails, JwtError> {
    let scope = claims
        .get("scope")
        .and_then(Value::as_str)
        .ok_or(JwtError::Claim("scope"))?;
    let member_id = match claims.get("memberId") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_i64().ok_or(JwtError::Claim("memberId"))?),
    };
    // `String.split(" ")` drops trailing empty strings but keeps inner ones.
    let mut authorities: Vec<String> = scope.split(' ').map(str::to_string).collect();
    while authorities.len() > 1 && authorities.last().is_some_and(String::is_empty) {
        authorities.pop();
    }
    Ok(PrincipalDetails::new(member_id, authorities))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_scope_and_member_id() {
        let principal = principal_from_claims(&json!({
            "scope": "ROLE_USER WORDONLINE_ADMIN",
            "memberId": 42
        }))
        .unwrap();
        assert_eq!(principal.member_id, Some(42));
        assert_eq!(principal.authorities, vec!["ROLE_USER", "WORDONLINE_ADMIN"]);
        assert_eq!(principal.get_username(), "user42");
    }

    #[test]
    fn a_service_token_has_no_member_id() {
        let principal = principal_from_claims(&json!({"scope": "WORDONLINE_SERVER"})).unwrap();
        assert_eq!(principal.member_id, None);
        assert!(principal.has_authority("WORDONLINE_SERVER"));
    }

    #[test]
    fn a_missing_or_non_string_scope_is_invalid() {
        assert!(principal_from_claims(&json!({"memberId": 1})).is_err());
        assert!(principal_from_claims(&json!({"scope": ["A"]})).is_err());
        assert!(principal_from_claims(&json!({"scope": "A", "memberId": "1"})).is_err());
    }
}
