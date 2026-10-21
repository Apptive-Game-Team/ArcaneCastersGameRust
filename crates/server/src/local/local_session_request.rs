//! Port of `J/local/LocalSessionRequest.java`.

use ac_protocol::common::SessionType;
use serde::Deserialize;

use crate::game::config::game_tick_properties::DEFAULT_TICK_RATE;

pub const MAXIMUM_SESSION_ID_LENGTH: usize = 64;
const MINIMUM_NOVICE_PROGRESS: f64 = 0.5;
const MAXIMUM_NOVICE_PROGRESS: f64 = 1.0;

/// Body of `POST /api/local/sessions`: the lobby's `POST /api/local-sessions` response, passed
/// through by the client unchanged, plus the tick rate the client chose. Fields this server does
/// not need (`leftUser`, `rightUser`, `issuedAt`) are accepted and ignored.
///
/// Plain types rather than enums: a malformed value has to come back as 400 from
/// [`validate`](Self::validate), and a body that does not parse at all is a 500, as every
/// unreadable body is on the Java server.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSessionRequest {
    pub session_id: Option<String>,
    #[serde(rename = "type")]
    pub session_type: Option<String>,
    pub scenario_id: Option<i64>,
    pub left_user_id: Option<i64>,
    pub right_user_id: Option<i64>,
    pub left_deck_card_ids: Option<Vec<Option<i64>>>,
    pub owned_magic_ids: Option<Vec<Option<i64>>>,
    pub novice_progress: Option<f64>,
    pub static_version: Option<String>,
    pub tick_rate: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedLocalSession {
    pub session_id: String,
    pub session_type: SessionType,
    pub scenario_id: Option<i64>,
    pub left_user_id: i64,
    pub right_user_id: i64,
    pub left_deck_card_ids: Vec<i64>,
    pub owned_magic_ids: Vec<i64>,
    pub novice_progress: f64,
    pub static_version: Option<String>,
    pub tick_rate: i32,
}

impl LocalSessionRequest {
    /// `Err` carries a message naming the offending field (Java's `IllegalArgumentException`).
    pub fn validate(&self, maximum_tick_rate: i32) -> Result<ValidatedLocalSession, String> {
        let session_id = self
            .session_id
            .as_deref()
            .filter(|id| {
                !id.trim().is_empty() && id.encode_utf16().count() <= MAXIMUM_SESSION_ID_LENGTH
            })
            .ok_or_else(|| {
                format!("sessionId must be 1 to {MAXIMUM_SESSION_ID_LENGTH} characters")
            })?;
        let session_type = match self.session_type.as_deref() {
            Some("PRACTICE") => SessionType::Practice,
            Some("PVE") => SessionType::Pve,
            _ => return Err("type must be PRACTICE or PVE".to_string()),
        };
        let left_user_id = self
            .left_user_id
            .filter(|id| *id >= 0)
            .ok_or_else(|| "leftUserId must be a player id".to_string())?;
        if session_type == SessionType::Practice && !self.right_user_id.is_some_and(|id| id < 0) {
            return Err("a PRACTICE session needs a bot rightUserId".to_string());
        }
        if session_type == SessionType::Pve && self.scenario_id.is_none() {
            return Err("a PVE session needs scenarioId".to_string());
        }
        let left_deck_card_ids: Vec<i64> = self
            .left_deck_card_ids
            .as_deref()
            .filter(|ids| !ids.is_empty())
            .and_then(|ids| ids.iter().copied().collect::<Option<Vec<i64>>>())
            .ok_or_else(|| "leftDeckCardIds must list the deck's magic ids".to_string())?;
        let owned_magic_ids: Vec<i64> = self
            .owned_magic_ids
            .as_deref()
            .unwrap_or_default()
            .iter()
            .copied()
            .collect::<Option<Vec<i64>>>()
            .ok_or_else(|| "ownedMagicIds must not contain null".to_string())?;
        let tick_rate = self.tick_rate.unwrap_or(DEFAULT_TICK_RATE as i32);
        if tick_rate <= 0 || tick_rate > maximum_tick_rate {
            return Err(format!(
                "tickRate must be between 1 and {maximum_tick_rate}"
            ));
        }
        let novice_progress = self
            .novice_progress
            .map_or(MAXIMUM_NOVICE_PROGRESS, |progress| {
                MINIMUM_NOVICE_PROGRESS.max(MAXIMUM_NOVICE_PROGRESS.min(progress))
            });
        Ok(ValidatedLocalSession {
            session_id: session_id.to_string(),
            session_type,
            scenario_id: self.scenario_id,
            left_user_id,
            right_user_id: if session_type == SessionType::Pve {
                -1
            } else {
                self.right_user_id.unwrap_or(-1)
            },
            left_deck_card_ids,
            owned_magic_ids,
            novice_progress,
            static_version: self.static_version.clone(),
            tick_rate,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn practice() -> LocalSessionRequest {
        LocalSessionRequest {
            session_id: Some("local-1".into()),
            session_type: Some("PRACTICE".into()),
            left_user_id: Some(5),
            right_user_id: Some(-17),
            left_deck_card_ids: Some(vec![Some(1), Some(1), Some(7)]),
            owned_magic_ids: Some(vec![Some(1), Some(7)]),
            novice_progress: Some(0.2),
            tick_rate: Some(60),
            ..LocalSessionRequest::default()
        }
    }

    #[test]
    fn validates_a_practice_request() {
        let session = practice().validate(1000).unwrap();
        assert_eq!(session.session_type, SessionType::Practice);
        assert_eq!(session.right_user_id, -17);
        assert_eq!(session.left_deck_card_ids, vec![1, 1, 7]);
        // Clamped to the tutorial's range.
        assert_eq!(session.novice_progress, 0.5);
        assert_eq!(session.tick_rate, 60);
    }

    #[test]
    fn a_pve_request_plays_against_the_dummy() {
        let mut request = practice();
        request.session_type = Some("PVE".into());
        request.scenario_id = Some(3);
        request.right_user_id = None;
        request.tick_rate = None;
        let session = request.validate(1000).unwrap();
        assert_eq!(session.right_user_id, -1);
        assert_eq!(session.tick_rate, DEFAULT_TICK_RATE as i32);
    }

    #[test]
    fn names_the_offending_field() {
        let reject = |change: fn(&mut LocalSessionRequest)| {
            let mut request = practice();
            change(&mut request);
            request.validate(1000).unwrap_err()
        };
        assert!(reject(|r| r.session_id = Some(" ".into())).contains("sessionId"));
        assert!(reject(|r| r.session_id = Some("x".repeat(65))).contains("sessionId"));
        assert!(reject(|r| r.session_type = Some("PVP".into())).contains("type"));
        assert!(reject(|r| r.left_user_id = Some(-3)).contains("leftUserId"));
        assert!(reject(|r| r.right_user_id = Some(4)).contains("bot rightUserId"));
        assert!(reject(|r| r.session_type = Some("PVE".into())).contains("scenarioId"));
        assert!(reject(|r| r.left_deck_card_ids = Some(vec![])).contains("leftDeckCardIds"));
        assert!(reject(|r| r.left_deck_card_ids = Some(vec![None])).contains("leftDeckCardIds"));
        assert!(reject(|r| r.owned_magic_ids = Some(vec![None])).contains("ownedMagicIds"));
        assert!(reject(|r| r.tick_rate = Some(1001)).contains("tickRate"));
        assert!(reject(|r| r.tick_rate = Some(0)).contains("tickRate"));
    }
}
