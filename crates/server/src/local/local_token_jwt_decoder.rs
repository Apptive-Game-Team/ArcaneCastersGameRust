//! Port of `J/local/LocalTokenJwtDecoder.java`.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use crate::auth::config::jwt_provider::JwtError;
use crate::auth::domain::principal_details::PrincipalDetails;

/// The authority a local player holds. Deliberately none of the shared servers' role names, so
/// no administrative or server-to-server endpoint opens to the local token.
pub const LOCAL_PLAYER_SCOPE: &str = "LOCAL_PLAYER";

/// The only credential a locally hosted server accepts is the token its client sent in the
/// `init` line. It is not a JWT; this decoder turns it into the [`PrincipalDetails`] the shared
/// authentication path already reads, so HTTP, the WebSocket handshake and STOMP CONNECT all
/// check it the same way.
///
/// The player behind the token is the left user of the most recently created local session. The
/// client never talks to this server as anyone else, and one client runs one session at a time.
pub struct LocalTokenJwtDecoder {
    token: Vec<u8>,
    member_id: AtomicI64,
    has_member: AtomicBool,
}

impl LocalTokenJwtDecoder {
    pub fn new(token: &str) -> Self {
        Self {
            token: token.as_bytes().to_vec(),
            member_id: AtomicI64::new(0),
            has_member: AtomicBool::new(false),
        }
    }

    pub fn set_member_id(&self, member_id: i64) {
        self.member_id.store(member_id, Ordering::Release);
        self.has_member.store(true, Ordering::Release);
    }

    pub fn decode(&self, presented: &str) -> Result<PrincipalDetails, JwtError> {
        if !constant_time_equals(&self.token, presented.as_bytes()) {
            return Err(JwtError::NotLocalToken);
        }
        let member_id = self
            .has_member
            .load(Ordering::Acquire)
            .then(|| self.member_id.load(Ordering::Acquire));
        Ok(PrincipalDetails::new(
            member_id,
            vec![LOCAL_PLAYER_SCOPE.to_string()],
        ))
    }
}

// `MessageDigest.isEqual`: the time taken does not depend on where the first difference is.
fn constant_time_equals(expected: &[u8], presented: &[u8]) -> bool {
    if expected.len() != presented.len() {
        return false;
    }
    expected
        .iter()
        .zip(presented)
        .fold(0u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abababababababababababababababababababababababababababababababab";

    #[test]
    fn accepts_only_the_init_token_and_speaks_for_the_last_session_player() {
        let decoder = LocalTokenJwtDecoder::new(TOKEN);
        let before = decoder.decode(TOKEN).unwrap();
        assert_eq!(before.member_id, None);
        assert!(before.has_authority(LOCAL_PLAYER_SCOPE));

        decoder.set_member_id(5);
        assert_eq!(decoder.decode(TOKEN).unwrap().member_id, Some(5));

        assert!(decoder.decode(&"cd".repeat(32)).is_err());
        assert!(decoder.decode("").is_err());
        assert!(decoder.decode(&TOKEN[1..]).is_err());
    }
}
