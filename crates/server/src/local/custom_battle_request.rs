use serde::Deserialize;

use super::local_database::LocalDatabase;

pub const OBSERVATION_SCHEMA: &str = "public-candidates-v5";
pub const ENGINE_REVISION: &str = env!("AC_BASE_REVISION");
pub const STATIC_SHA256: &str = "ac0ebac99a2c31b5faa8b4864b5c4340660bb2ab13e6191792532425a374bdd0";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomBattleRequest {
    pub session_id: String,
    pub human_id: i64,
    pub bot_id: i64,
    pub human_deck: Vec<i64>,
    pub bot_deck: Vec<i64>,
    pub static_sha256: String,
    pub observation_schema: String,
}

impl CustomBattleRequest {
    pub fn validate(&self, database: &LocalDatabase, loaded_hash: &str) -> Result<(), String> {
        self.validate_shape(loaded_hash)?;
        let supported = super::policy_observation::supported_magic_ids()?;
        for deck in [&self.human_deck, &self.bot_deck] {
            if deck.iter().any(|id| !supported.contains(id)) {
                return Err("magic is not supported by this policy".into());
            }
            let unique = deck.iter().collect::<std::collections::BTreeSet<_>>();
            if database.count_known_magics(deck) != unique.len() {
                return Err("unknown magic in custom battle deck".into());
            }
        }
        Ok(())
    }

    fn validate_shape(&self, loaded_hash: &str) -> Result<(), String> {
        if !self.session_id.starts_with("custom-")
            || self.session_id.len() > 64
            || !self
                .session_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err("invalid custom session id".into());
        }
        if self.human_id <= 0 || self.bot_id <= 0 || self.human_id == self.bot_id {
            return Err("custom participants must be distinct positive ids".into());
        }
        if self.static_sha256 != STATIC_SHA256
            || loaded_hash != STATIC_SHA256
            || self.observation_schema != OBSERVATION_SCHEMA
        {
            return Err("model/static/observation contract mismatch".into());
        }
        for deck in [&self.human_deck, &self.bot_deck] {
            if deck.len() != 15 || deck.iter().any(|id| *id <= 0) {
                return Err("custom battle requires two 15-card decks".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> CustomBattleRequest {
        CustomBattleRequest {
            session_id: "custom-test".into(),
            human_id: 1,
            bot_id: 2,
            human_deck: vec![1; 15],
            bot_deck: vec![1; 15],
            static_sha256: STATIC_SHA256.into(),
            observation_schema: OBSERVATION_SCHEMA.into(),
        }
    }

    #[test]
    fn rejects_ambiguous_participants_and_incompatible_data() {
        assert!(valid().validate_shape(STATIC_SHA256).is_ok());
        assert!(valid().validate_shape("different").is_err());
        let mut r = valid();
        r.bot_id = r.human_id;
        assert!(r.validate_shape(STATIC_SHA256).is_err());
        r = valid();
        r.bot_deck.pop();
        assert!(r.validate_shape(STATIC_SHA256).is_err());
        r = valid();
        r.session_id = "custom-../other".into();
        assert!(r.validate_shape(STATIC_SHA256).is_err());
        r = valid();
        r.observation_schema = "guessed".into();
        assert!(r.validate_shape(STATIC_SHA256).is_err());
    }
}
