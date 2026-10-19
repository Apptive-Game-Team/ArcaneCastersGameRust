//! STOMP inbound guard for game destinations, after `PlaygroundSubscriptionGuard`.
//!
//! No wildcard subscriptions or normal game inputs can reach a playground: a SUBSCRIBE or SEND
//! whose destination is under `/game/` and contains `*` or `?` is denied, and a destination
//! naming a `playground-` session is allowed only as a SUBSCRIBE to
//! `/game/{sessionId}/frameInfos/{memberId}` by the administrator who owns that playground.
//! The guard runs whether or not the playground is enabled, as in Java.

use ac_protocol::stomp::{Command, Frame};

use crate::auth::config::web_security_config::ADMINS;
use crate::auth::domain::principal_details::PrincipalDetails;
use crate::playground::PlaygroundHooks;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccessDenied {
    #[error("Wildcard game subscriptions are not supported.")]
    Wildcard,
    #[error("Invalid playground subscription.")]
    InvalidPlayground,
    #[error("Playground subscription denied.")]
    PlaygroundDenied,
}

pub fn pre_send(
    frame: &Frame,
    user: Option<&PrincipalDetails>,
    playground: &dyn PlaygroundHooks,
) -> Result<(), AccessDenied> {
    if frame.command != Command::Subscribe && frame.command != Command::Send {
        return Ok(());
    }
    let Some(destination) = frame.destination() else {
        return Ok(());
    };
    if destination.starts_with("/game/") && (destination.contains('*') || destination.contains('?'))
    {
        return Err(AccessDenied::Wildcard);
    }
    if !destination.contains("playground-") {
        return Ok(());
    }
    // Java's `String.split("/")` drops trailing empty strings.
    let mut parts: Vec<&str> = destination.split('/').collect();
    while parts.last().is_some_and(|part| part.is_empty()) {
        parts.pop();
    }
    let member_id = user.and_then(|principal| principal.member_id);
    let (Some(principal), Some(member_id)) = (user, member_id) else {
        return Err(AccessDenied::InvalidPlayground);
    };
    if frame.command != Command::Subscribe
        || parts.len() != 5
        || parts[1] != "game"
        || parts[3] != "frameInfos"
    {
        return Err(AccessDenied::InvalidPlayground);
    }
    let owner = playground.accepting_playground_owner(parts[2]);
    if owner != Some(member_id)
        || parts[4] != member_id.to_string()
        || !principal.has_any_authority(&ADMINS)
    {
        return Err(AccessDenied::PlaygroundDenied);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct OwnedBy(i64);

    impl PlaygroundHooks for OwnedBy {
        fn accepting_playground_owner(&self, session_id: &str) -> Option<i64> {
            (session_id == "playground-1").then_some(self.0)
        }
    }

    fn subscribe(destination: &str) -> Frame {
        Frame::new(Command::Subscribe)
            .with_header("destination", destination)
            .with_header("id", "sub-0")
    }

    fn admin(id: i64) -> PrincipalDetails {
        PrincipalDetails::new(Some(id), vec!["WORDONLINE_ADMIN".to_string()])
    }

    #[test]
    fn denies_wildcards_under_game() {
        let hooks = OwnedBy(7);
        assert_eq!(
            pre_send(&subscribe("/game/**"), Some(&admin(7)), &hooks),
            Err(AccessDenied::Wildcard)
        );
        assert_eq!(
            pre_send(&subscribe("/game/s?/frameInfos/0"), None, &hooks),
            Err(AccessDenied::Wildcard)
        );
        assert_eq!(pre_send(&subscribe("/topic/*"), None, &hooks), Ok(()));
    }

    #[test]
    fn lets_ordinary_game_subscriptions_through() {
        assert_eq!(
            pre_send(&subscribe("/game/s1/frameInfos/0"), None, &OwnedBy(7)),
            Ok(())
        );
    }

    #[test]
    fn only_the_owning_admin_may_subscribe_to_a_playground() {
        let hooks = OwnedBy(7);
        let destination = "/game/playground-1/frameInfos/7";
        assert_eq!(
            pre_send(&subscribe(destination), Some(&admin(7)), &hooks),
            Ok(())
        );
        assert_eq!(
            pre_send(&subscribe(destination), Some(&admin(8)), &hooks),
            Err(AccessDenied::PlaygroundDenied)
        );
        let player = PrincipalDetails::new(Some(7), vec!["ROLE_USER".to_string()]);
        assert_eq!(
            pre_send(&subscribe(destination), Some(&player), &hooks),
            Err(AccessDenied::PlaygroundDenied)
        );
        assert_eq!(
            pre_send(&subscribe(destination), None, &hooks),
            Err(AccessDenied::InvalidPlayground)
        );
        let send =
            Frame::new(Command::Send).with_header("destination", "/app/game/input/playground-1/7");
        assert_eq!(
            pre_send(&send, Some(&admin(7)), &hooks),
            Err(AccessDenied::InvalidPlayground)
        );
    }

    /// A playground whose loop expired, closed or ended: the hooks see no accepting owner.
    struct NotAccepting;

    impl PlaygroundHooks for NotAccepting {}

    #[test]
    fn only_a_live_owner_administrator_may_subscribe_to_their_own_destination() {
        let hooks = OwnedBy(7);
        // the owner, but another member's destination
        assert_eq!(
            pre_send(
                &subscribe("/game/playground-1/frameInfos/0"),
                Some(&admin(7)),
                &hooks
            ),
            Err(AccessDenied::PlaygroundDenied)
        );
        // the owner of a playground that no longer accepts commands
        assert_eq!(
            pre_send(
                &subscribe("/game/playground-1/frameInfos/7"),
                Some(&admin(7)),
                &NotAccepting
            ),
            Err(AccessDenied::PlaygroundDenied)
        );
        // the wrong shape of destination
        assert_eq!(
            pre_send(
                &subscribe("/game/playground-1/frameInfo/7"),
                Some(&admin(7)),
                &hooks
            ),
            Err(AccessDenied::InvalidPlayground)
        );
    }

    #[test]
    fn wildcard_and_missing_sessions_are_rejected_but_ordinary_destinations_pass() {
        let hooks = OwnedBy(7);
        assert_eq!(
            pre_send(&subscribe("/game/*/frameInfos/0"), Some(&admin(7)), &hooks),
            Err(AccessDenied::Wildcard)
        );
        assert_eq!(
            pre_send(
                &subscribe("/game/playground-test/frameInfos/7"),
                Some(&admin(7)),
                &hooks
            ),
            Err(AccessDenied::PlaygroundDenied)
        );
        let player = PrincipalDetails::new(Some(7), Vec::new());
        assert_eq!(
            pre_send(
                &subscribe("/game/normal/frameInfos/7"),
                Some(&player),
                &hooks
            ),
            Ok(())
        );
    }
}
