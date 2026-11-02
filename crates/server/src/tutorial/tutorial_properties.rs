use crate::config::property_source::{ConfigError, DurationUnit, PropertySource};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TutorialProperties {
    pub max_battles: usize,
    pub max_objects: usize,
    pub lifetime: Duration,
}

impl TutorialProperties {
    pub fn from_source(source: &PropertySource) -> Result<Self, ConfigError> {
        let max_battles: usize =
            source.parsed(&["TUTORIAL_MAXBATTLES", "TUTORIAL_MAX_BATTLES"], 0)?;
        let max_objects: usize =
            source.parsed(&["TUTORIAL_MAXOBJECTS", "TUTORIAL_MAX_OBJECTS"], 0)?;
        let limits = Self {
            max_battles: if max_battles == 0 { 64 } else { max_battles },
            max_objects: if max_objects == 0 { 256 } else { max_objects },
            lifetime: source.duration(
                &["TUTORIAL_LIFETIME"],
                Duration::from_secs(1200),
                DurationUnit::Millis,
            )?,
        };
        if limits.max_objects < 32 || limits.lifetime.is_zero() {
            return Err(ConfigError {
                key: "tutorial".into(),
                value: "limits".into(),
                reason: "Invalid tutorial limits".into(),
            });
        }
        Ok(limits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_zero_fallbacks_and_relaxed_names_match_java() {
        let defaults = TutorialProperties::from_source(&PropertySource::default()).unwrap();
        assert_eq!(defaults.max_battles, 64);
        assert_eq!(defaults.max_objects, 256);
        assert_eq!(defaults.lifetime, Duration::from_secs(1200));
        let zero = TutorialProperties::from_source(&PropertySource::from_pairs(&[
            ("TUTORIAL_MAX_BATTLES", "0"),
            ("TUTORIAL_MAX_OBJECTS", "0"),
        ]))
        .unwrap();
        assert_eq!(zero, defaults);
        let custom = TutorialProperties::from_source(&PropertySource::from_pairs(&[
            ("TUTORIAL_MAXBATTLES", "2"),
            ("TUTORIAL_MAXOBJECTS", "32"),
            ("TUTORIAL_LIFETIME", "30s"),
        ]))
        .unwrap();
        assert_eq!(
            (custom.max_battles, custom.max_objects, custom.lifetime),
            (2, 32, Duration::from_secs(30))
        );
    }

    #[test]
    fn invalid_limits_fail_startup() {
        for (key, value) in [
            ("TUTORIAL_MAX_BATTLES", "-1"),
            ("TUTORIAL_MAX_OBJECTS", "31"),
            ("TUTORIAL_LIFETIME", "0"),
            ("TUTORIAL_LIFETIME", "-1s"),
        ] {
            assert!(
                TutorialProperties::from_source(&PropertySource::from_pairs(&[(key, value)]))
                    .is_err(),
                "{key}={value}"
            );
        }
    }
}
