//! A STOMP CONNECT needs `Authorization: Bearer <jwt>` as a native header; the verified
//! principal becomes the user of the STOMP session.

use ac_protocol::stomp::Frame;

use crate::auth::config::jwt_provider::{JWT_PREFIX, JwtProvider};
use crate::auth::domain::principal_details::PrincipalDetails;
use crate::service::localization_service::{Locale, get_message};

/// `IllegalArgumentException(error.token.invalid)` in Java; the message is only logged, the
/// client gets Spring's generic ERROR frame.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct InvalidToken(pub String);

pub async fn pre_send_connect(
    frame: &Frame,
    jwt_provider: &JwtProvider,
) -> Result<PrincipalDetails, InvalidToken> {
    let invalid = || InvalidToken(get_message("error.token.invalid", Locale::Korean));
    let token = frame
        .header("Authorization")
        .and_then(|value| value.strip_prefix(JWT_PREFIX))
        .ok_or_else(invalid)?;
    jwt_provider
        .get_authentication(token)
        .await
        .map_err(|_| invalid())
}
