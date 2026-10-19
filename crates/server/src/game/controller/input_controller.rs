//! `@MessageMapping("/game/input/{sessionId}/{userId}")`: player input over STOMP.
//!
//! The routing and the caller check live here; what an input does (queue it for the loop
//! thread, answer pings, emotes) is the session track's [`InputHooks`]. As in Spring, an error
//! in a message handler is logged and never reaches the client as an ERROR frame.

use crate::auth::domain::principal_details::PrincipalDetails;
use crate::service::localization_service::{Locale, get_message};

/// Filled in by the session track.
pub trait InputHooks: Send + Sync {
    /// One `SEND` to `/app/game/input/{session_id}/{user_id}` whose `user_id` is the caller's
    /// own member id. Runs on the connection's WebSocket task, so it must not block: queue
    /// anything that touches game state for the loop thread. `payload` is the raw JSON body
    /// (`InputRequestDto`). An `Err` is logged.
    fn handle_input(
        &self,
        _session_id: &str,
        _user_id: i64,
        _principal: &PrincipalDetails,
        _payload: &[u8],
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

const INPUT_PREFIX: &str = "/game/input/";

/// Splits `/game/input/{sessionId}/{userId}` (the destination after `/app`).
pub fn match_input_destination(destination: &str) -> Option<(&str, &str)> {
    let rest = destination.strip_prefix(INPUT_PREFIX)?;
    let mut segments = rest.split('/').filter(|segment| !segment.is_empty());
    let (Some(session_id), Some(user_id), None) =
        (segments.next(), segments.next(), segments.next())
    else {
        return None;
    };
    Some((session_id, user_id))
}

/// Handles a SEND already matched to the input mapping. Returns `false` when the destination
/// did not match, so the caller can treat it as unmapped.
pub fn handle_input(
    destination: &str,
    user: Option<&PrincipalDetails>,
    payload: &[u8],
    hooks: &dyn InputHooks,
) -> bool {
    let Some((session_id, user_id)) = match_input_destination(destination) else {
        return false;
    };
    let result = (|| {
        let user_id: i64 = user_id.parse().map_err(|_| {
            anyhow::anyhow!("Failed to convert value of type 'java.lang.String' to required type 'long'; For input string: \"{user_id}\"")
        })?;
        let principal = user.ok_or_else(|| anyhow::anyhow!("No authenticated principal"))?;
        if principal.get_uid() != Some(user_id) {
            anyhow::bail!(
                "{}",
                get_message("error.authorization.denied", Locale::Korean)
            );
        }
        hooks.handle_input(session_id, user_id, principal, payload)
    })();
    if let Err(error) = result {
        tracing::error!("Unhandled exception from message handler method: {error:#}");
    }
    true
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Recorded(Mutex<Vec<(String, i64, Vec<u8>)>>);

    impl InputHooks for Recorded {
        fn handle_input(
            &self,
            session_id: &str,
            user_id: i64,
            _principal: &PrincipalDetails,
            payload: &[u8],
        ) -> anyhow::Result<()> {
            self.0
                .lock()
                .unwrap()
                .push((session_id.to_string(), user_id, payload.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn matches_the_input_mapping() {
        assert_eq!(
            match_input_destination("/game/input/s1/7"),
            Some(("s1", "7"))
        );
        assert_eq!(match_input_destination("/game/input/s1"), None);
        assert_eq!(match_input_destination("/game/input/s1/7/x"), None);
        assert_eq!(match_input_destination("/game/other/s1/7"), None);
    }

    #[test]
    fn forwards_only_the_callers_own_input() {
        let hooks = Recorded::default();
        let player = PrincipalDetails::new(Some(7), vec![]);
        assert!(handle_input(
            "/game/input/s1/7",
            Some(&player),
            b"{}",
            &hooks
        ));
        assert!(handle_input(
            "/game/input/s1/8",
            Some(&player),
            b"{}",
            &hooks
        ));
        assert!(handle_input(
            "/game/input/s1/x",
            Some(&player),
            b"{}",
            &hooks
        ));
        assert!(handle_input("/game/input/s1/7", None, b"{}", &hooks));
        assert!(!handle_input("/game/nothing", Some(&player), b"{}", &hooks));
        let recorded = hooks.0.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0], ("s1".to_string(), 7, b"{}".to_vec()));
    }
}
