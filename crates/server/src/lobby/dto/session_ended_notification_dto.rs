//! Body of `POST /api/internal/game-sessions/{sessionId}/ended`.
//!
//! The instance id lets the lobby tell "this session really finished here" from a stale report
//! sent by a process that has since restarted. The session id travels in the path, so the body
//! stays a single field on purpose.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEndedNotificationDto {
    pub instance_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture shared with the lobby (`src/test/resources/contract/` in both repositories).
    const FIXTURE: &str = r#"{
  "instanceId": "00000000-0000-0000-0000-000000000001"
}"#;

    #[test]
    fn notification_body_matches_the_shared_fixture() {
        let body = SessionEndedNotificationDto {
            instance_id: "00000000-0000-0000-0000-000000000001".to_string(),
        };
        let expected: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        assert_eq!(serde_json::to_value(&body).unwrap(), expected);
        assert_eq!(expected.as_object().unwrap().len(), 1);
    }
}
