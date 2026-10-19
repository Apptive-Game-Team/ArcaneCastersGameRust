//! Supplies the service-to-service bearer token used for lobby calls.
//!
//! This server only verifies JWTs against account's JSON Web Key Set and therefore cannot mint
//! a JWT of its own, so it mirrors the lobby's outbound convention: a token issued elsewhere is
//! dropped on disk and read from a configured path. Nothing here ever logs the token value.
//!
//! The token is read lazily and cached only on success, so a token file that is mounted after
//! boot still gets picked up without a restart.

use std::sync::{PoisonError, RwLock};

use crate::lobby::config::lobby_properties::LobbyProperties;

#[derive(Debug)]
pub struct LobbyServiceTokenProvider {
    service_token_path: Option<String>,
    cached_token: RwLock<Option<String>>,
}

impl LobbyServiceTokenProvider {
    pub fn new(properties: &LobbyProperties) -> LobbyServiceTokenProvider {
        LobbyServiceTokenProvider {
            service_token_path: properties.service_token_path.clone(),
            cached_token: RwLock::new(None),
        }
    }

    /// The bearer token, or `None` when none is configured or readable. Callers treat `None` as
    /// "send unauthenticated and let the lobby decide", never as an error.
    pub fn get_token(&self) -> Option<String> {
        if let Some(token) = self
            .cached_token
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Some(token);
        }
        let Some(token_path) = self
            .service_token_path
            .as_deref()
            .filter(|path| !path.trim().is_empty())
        else {
            tracing::warn!(
                "[Lobby] Service token path is not configured; lobby calls go out unauthenticated"
            );
            return None;
        };
        self.read_token(token_path)
    }

    fn read_token(&self, token_path: &str) -> Option<String> {
        match std::fs::read_to_string(token_path) {
            Ok(content) => {
                let token = content.trim();
                if token.is_empty() {
                    tracing::warn!("[Lobby] Service token file is empty; path: {token_path}");
                    return None;
                }
                *self
                    .cached_token
                    .write()
                    .unwrap_or_else(PoisonError::into_inner) = Some(token.to_string());
                tracing::info!("[Lobby] Service token loaded; path: {token_path}");
                Some(token.to_string())
            }
            Err(error) => {
                tracing::warn!("[Lobby] Failed to read service token; path: {token_path}: {error}");
                None
            }
        }
    }
}
