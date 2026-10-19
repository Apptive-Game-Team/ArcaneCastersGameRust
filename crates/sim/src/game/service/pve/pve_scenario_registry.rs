//! Port of `J/game/service/pve/PveScenarioRegistry.java`.

use std::sync::Arc;

use thiserror::Error;

use crate::game::domain::pve::pve_scenario::PveScenario;

/// Failure to read a scenario (the database is down, a row does not convert).
#[derive(Debug, Error)]
#[error("{0}")]
pub struct PveScenarioSourceError(pub String);

/// `PveScenarioRepository.findById`. `ac-data` implements it: it reads the rows, calls
/// [`build_scenario`](super::pve_scenario_rows::build_scenario) and maps its error into
/// [`PveScenarioSourceError`]. `Ok(None)` is a scenario with no installer row.
pub trait PveScenarioSource: Send + Sync {
    fn find_by_id(&self, scenario_id: i64) -> Result<Option<PveScenario>, PveScenarioSourceError>;
}

#[derive(Debug, Error)]
pub enum PveScenarioRegistryError {
    /// Java: `IllegalArgumentException("Unknown scenarioId: " + scenarioId)`.
    #[error("Unknown scenarioId: {0}")]
    UnknownScenario(i64),
    #[error(transparent)]
    Source(#[from] PveScenarioSourceError),
}

#[derive(Clone)]
pub struct PveScenarioRegistry {
    source: Arc<dyn PveScenarioSource>,
}

impl PveScenarioRegistry {
    pub fn new(source: Arc<dyn PveScenarioSource>) -> Self {
        Self { source }
    }

    pub fn get_scenario(&self, scenario_id: i64) -> Result<PveScenario, PveScenarioRegistryError> {
        self.source
            .find_by_id(scenario_id)?
            .ok_or(PveScenarioRegistryError::UnknownScenario(scenario_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::pve::pve_scenario_rules::PveScenarioRules;

    struct OneScenario;

    impl PveScenarioSource for OneScenario {
        fn find_by_id(
            &self,
            scenario_id: i64,
        ) -> Result<Option<PveScenario>, PveScenarioSourceError> {
            Ok((scenario_id == 1).then(|| {
                PveScenario::without_shields(
                    vec![],
                    vec![],
                    vec![],
                    PveScenarioRules::default_rules(),
                )
            }))
        }
    }

    #[test]
    fn unknown_scenario_id_fails_with_the_java_message() {
        let registry = PveScenarioRegistry::new(Arc::new(OneScenario));
        assert!(registry.get_scenario(1).is_ok());
        assert_eq!(
            registry.get_scenario(7).unwrap_err().to_string(),
            "Unknown scenarioId: 7"
        );
    }
}
