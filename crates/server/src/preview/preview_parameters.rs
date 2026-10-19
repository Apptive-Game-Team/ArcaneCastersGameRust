//! Port of `J/preview/PreviewParameters.java`: the immutable parameter snapshot one capture
//! reads, with the reads it made and the guards that belong to the capture only.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use ac_sim::game::domain::parameters::ParameterSource;

/// One capture's parameter source. Every value handed out is validated and recorded under
/// `lower(object) + "." + parameter`, so the recording can say which inputs it used.
#[derive(Debug)]
pub struct PreviewParameters {
    values: BTreeMap<String, f64>,
    reads: Mutex<BTreeMap<String, f64>>,
}

impl PreviewParameters {
    pub fn new(values: BTreeMap<String, f64>) -> Self {
        Self {
            values,
            reads: Mutex::new(BTreeMap::new()),
        }
    }

    /// The inputs read so far, sorted by key (`reads`).
    pub fn reads(&self) -> BTreeMap<String, f64> {
        self.lock_reads().clone()
    }

    fn lock_reads(&self) -> MutexGuard<'_, BTreeMap<String, f64>> {
        self.reads
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn validate(parameter: &str, value: f64) {
        if !value.is_finite() || (parameter.ends_with("interval") && value <= 0.0) {
            panic!("Invalid preview input: {parameter}");
        }
    }
}

impl ParameterSource for PreviewParameters {
    /// `getValue(object, parameter)`: a missing input fails the recording.
    fn find_value(&self, game_object: &str, parameter: &str) -> Option<f64> {
        let key = format!("{}.{}", game_object.to_lowercase(), parameter);
        let Some(&value) = self.values.get(&key) else {
            panic!("Missing preview input: {key}");
        };
        Self::validate(parameter, value);
        self.lock_reads().insert(key, value);
        Some(value)
    }

    fn value_or_default(&self, game_object: &str, parameter: &str, default_value: f64) -> f64 {
        let key = format!("{}.{}", game_object.to_lowercase(), parameter);
        let value = self.values.get(&key).copied().unwrap_or(default_value);
        Self::validate(parameter, value);
        self.lock_reads().insert(key, value);
        value
    }

    /// An integer interval that truncates to zero (0.8 read as an int) would never let a timed
    /// behavior finish its catch-up loop.
    fn validate_int_value(&self, parameter: &str, value: i32) -> i32 {
        if parameter.ends_with("interval") && value <= 0 {
            panic!("Preview integer interval must be positive: {parameter}");
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Arc;

    use ac_sim::game::domain::parameter::{GameObjectKey, ParameterKey};
    use ac_sim::game::domain::parameters::Parameters;

    use super::*;

    fn parameters(values: &[(&str, f64)]) -> (Arc<PreviewParameters>, Parameters) {
        let source = Arc::new(PreviewParameters::new(
            values
                .iter()
                .map(|(key, value)| (key.to_string(), *value))
                .collect(),
        ));
        (source.clone(), Parameters::new(source))
    }

    #[test]
    fn records_reads_and_defaults() {
        let (source, parameters) = parameters(&[("fire_shot.damage", 100.0)]);
        assert_eq!(parameters.get_value("FIRE_SHOT", "damage"), 100.0);
        assert_eq!(
            parameters.get_value_or_default("fire_shot", "speed", 6.0),
            6.0
        );
        assert_eq!(
            source.reads(),
            BTreeMap::from([
                ("fire_shot.damage".to_string(), 100.0),
                ("fire_shot.speed".to_string(), 6.0),
            ])
        );
    }

    #[test]
    fn rejects_missing_non_finite_and_zero_intervals() {
        let (_, parameters) = parameters(&[
            ("fire_shot.damage", f64::NAN),
            ("vine_colony.attack_interval", 0.8),
        ]);
        assert!(
            catch_unwind(AssertUnwindSafe(
                || parameters.get_value("fire_shot", "damage")
            ))
            .is_err()
        );
        assert!(
            catch_unwind(AssertUnwindSafe(
                || parameters.get_value("fire_shot", "speed")
            ))
            .is_err()
        );
        assert!(
            catch_unwind(AssertUnwindSafe(|| parameters.get_value_or_default(
                "x",
                "attack_interval",
                0.0
            )))
            .is_err()
        );
        // 0.8 passes as a double but truncates to zero as an integer interval.
        assert_eq!(parameters.get_value("vine_colony", "attack_interval"), 0.8);
        assert!(
            catch_unwind(AssertUnwindSafe(|| parameters
                .object(GameObjectKey::VineColony)
                .int_value(ParameterKey::AttackInterval)))
            .is_err()
        );
    }
}
