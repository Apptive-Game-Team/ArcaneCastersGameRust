//! Where configuration values come from, after Spring's environment.
//!
//! `application.yml` resolves every value through a `${ENV_NAME:default}` placeholder, and
//! `spring.config.import: optional:file:.env[.properties]` adds a `.env` file in the working
//! directory read as Java properties. Process environment variables take precedence over that
//! file, as they do in Spring.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("Invalid value for {key}: '{value}' ({reason})")]
pub struct ConfigError {
    pub key: String,
    pub value: String,
    pub reason: String,
}

impl ConfigError {
    fn new(key: &str, value: &str, reason: impl Into<String>) -> ConfigError {
        ConfigError {
            key: key.to_string(),
            value: value.to_string(),
            reason: reason.into(),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct PropertySource {
    env: HashMap<String, String>,
    dotenv: HashMap<String, String>,
}

impl PropertySource {
    /// The process environment plus `./.env` when it exists.
    pub fn from_process() -> PropertySource {
        let env = std::env::vars().collect();
        let dotenv = read_properties_file(Path::new(".env")).unwrap_or_default();
        PropertySource { env, dotenv }
    }

    pub fn from_maps(env: HashMap<String, String>, dotenv: HashMap<String, String>) -> Self {
        PropertySource { env, dotenv }
    }

    /// Test helper: a source made of `(name, value)` pairs.
    pub fn from_pairs(pairs: &[(&str, &str)]) -> PropertySource {
        let env = pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        PropertySource {
            env,
            dotenv: HashMap::new(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .or_else(|| self.dotenv.get(name))
            .map(String::as_str)
    }

    /// The first of `names` that is set. Spring's relaxed binding accepts both
    /// `GAME_TICKRATE` and the legacy `GAME_TICK_RATE` for `game.tick-rate`, in that order.
    pub fn first(&self, names: &[&'static str]) -> Option<(&'static str, &str)> {
        names
            .iter()
            .find_map(|name| self.get(name).map(|value| (*name, value)))
    }

    pub fn string(&self, name: &str) -> Option<String> {
        self.get(name).map(str::to_string)
    }

    /// `${NAME:default}`. An empty value counts as unset for typed values, where Spring would
    /// convert it to null and the property record would fall back to its default.
    pub fn parsed<T: std::str::FromStr>(
        &self,
        names: &[&'static str],
        default: T,
    ) -> Result<T, ConfigError> {
        match self.first(names) {
            Some((_, value)) if value.trim().is_empty() => Ok(default),
            Some((name, value)) => value
                .trim()
                .parse::<T>()
                .map_err(|_| ConfigError::new(name, value, "not a number")),
            None => Ok(default),
        }
    }

    pub fn optional_parsed<T: std::str::FromStr>(
        &self,
        name: &str,
    ) -> Result<Option<T>, ConfigError> {
        match self.get(name) {
            Some(value) if value.trim().is_empty() => Ok(None),
            Some(value) => value
                .trim()
                .parse::<T>()
                .map(Some)
                .map_err(|_| ConfigError::new(name, value, "not a number")),
            None => Ok(None),
        }
    }

    pub fn boolean(&self, names: &[&'static str], default: bool) -> Result<bool, ConfigError> {
        match self.first(names) {
            Some((_, value)) if value.trim().is_empty() => Ok(default),
            Some((name, value)) => {
                parse_bool(value).ok_or_else(|| ConfigError::new(name, value, "not a boolean"))
            }
            None => Ok(default),
        }
    }

    /// A `java.time.Duration` property. `default_unit` is the unit of a bare number: Spring
    /// reads `5000` as milliseconds unless the property declares `@DurationUnit`.
    pub fn duration(
        &self,
        names: &[&'static str],
        default: Duration,
        default_unit: DurationUnit,
    ) -> Result<Duration, ConfigError> {
        match self.first(names) {
            Some((_, value)) if value.trim().is_empty() => Ok(default),
            Some((name, value)) => parse_duration(value, default_unit)
                .ok_or_else(|| ConfigError::new(name, value, "not a duration")),
            None => Ok(default),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurationUnit {
    Millis,
    Seconds,
}

/// Spring's `StringToBooleanConverter`.
pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" | "1" => Some(true),
        "false" | "off" | "no" | "0" => Some(false),
        _ => None,
    }
}

/// Spring's `DurationStyle`: simple (`500ms`, `10s`, `5m`, `2h`, `1d`, or a bare number in
/// `default_unit`) or ISO-8601 (`PT5M`).
pub fn parse_duration(value: &str, default_unit: DurationUnit) -> Option<Duration> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if text.starts_with(['P', 'p']) {
        return parse_iso_duration(text);
    }
    let digits_end = text
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    let amount: u64 = text[..digits_end].parse().ok()?;
    let unit = text[digits_end..].to_ascii_lowercase();
    Some(match unit.as_str() {
        "" => match default_unit {
            DurationUnit::Millis => Duration::from_millis(amount),
            DurationUnit::Seconds => Duration::from_secs(amount),
        },
        "ns" => Duration::from_nanos(amount),
        "us" => Duration::from_micros(amount),
        "ms" => Duration::from_millis(amount),
        "s" => Duration::from_secs(amount),
        "m" => Duration::from_secs(amount.checked_mul(60)?),
        "h" => Duration::from_secs(amount.checked_mul(3600)?),
        "d" => Duration::from_secs(amount.checked_mul(86_400)?),
        _ => return None,
    })
}

fn parse_iso_duration(text: &str) -> Option<Duration> {
    let upper = text.to_ascii_uppercase();
    let rest = upper.strip_prefix('P')?;
    let (days_part, time_part) = match rest.split_once('T') {
        Some((days, time)) => (days, Some(time)),
        None => (rest, None),
    };
    let mut total = 0f64;
    if !days_part.is_empty() {
        total += days_part.strip_suffix('D')?.parse::<f64>().ok()? * 86_400.0;
    }
    if let Some(mut time) = time_part {
        for (suffix, factor) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
            if let Some(index) = time.find(suffix) {
                total += time[..index].parse::<f64>().ok()? * factor;
                time = &time[index + 1..];
            }
        }
        if !time.is_empty() {
            return None;
        }
    }
    if total < 0.0 || !total.is_finite() {
        return None;
    }
    Some(Duration::from_secs_f64(total))
}

fn read_properties_file(path: &Path) -> Option<HashMap<String, String>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(parse_properties(&text))
}

/// A subset of `java.util.Properties` text format: `key=value` or `key:value` lines, `#` and
/// `!` comments, surrounding whitespace around the key and before the value dropped. Values
/// are taken literally, quotes included, as Java does.
pub fn parse_properties(text: &str) -> HashMap<String, String> {
    let mut properties = HashMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let separator = line.find(['=', ':']);
        let (key, value) = match separator {
            Some(index) => (&line[..index], &line[index + 1..]),
            None => (line, ""),
        };
        properties.insert(key.trim().to_string(), value.trim_start().to_string());
    }
    properties
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_wins_over_dotenv_file() {
        let source = PropertySource::from_maps(
            HashMap::from([("PORT".to_string(), "9000".to_string())]),
            parse_properties("PORT=8000\nDOMAIN = example.com\n# comment\n"),
        );
        assert_eq!(source.get("PORT"), Some("9000"));
        assert_eq!(source.get("DOMAIN"), Some("example.com"));
    }

    #[test]
    fn durations_read_like_spring() {
        assert_eq!(
            parse_duration("5m", DurationUnit::Millis),
            Some(Duration::from_secs(300))
        );
        assert_eq!(
            parse_duration("10s", DurationUnit::Millis),
            Some(Duration::from_secs(10))
        );
        assert_eq!(
            parse_duration("1000", DurationUnit::Millis),
            Some(Duration::from_millis(1000))
        );
        assert_eq!(
            parse_duration("PT5M", DurationUnit::Millis),
            Some(Duration::from_secs(300))
        );
        assert_eq!(
            parse_duration("PT0.5S", DurationUnit::Millis),
            Some(Duration::from_millis(500))
        );
        assert_eq!(parse_duration("five", DurationUnit::Millis), None);
    }

    #[test]
    fn booleans_read_like_spring() {
        assert_eq!(parse_bool("TRUE"), Some(true));
        assert_eq!(parse_bool("off"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }

    #[test]
    fn relaxed_names_prefer_the_canonical_form() {
        let source =
            PropertySource::from_pairs(&[("GAME_TICK_RATE", "30"), ("GAME_TICKRATE", "60")]);
        assert_eq!(
            source.parsed::<u32>(&["GAME_TICKRATE", "GAME_TICK_RATE"], 20),
            Ok(60)
        );
        let source = PropertySource::from_pairs(&[("GAME_TICK_RATE", "30")]);
        assert_eq!(
            source.parsed::<u32>(&["GAME_TICKRATE", "GAME_TICK_RATE"], 20),
            Ok(30)
        );
    }
}
