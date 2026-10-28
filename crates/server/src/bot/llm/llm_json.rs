//! The JSON values the LLM requests carry, in insertion order. No Java file maps here: Java builds
//! the request bodies from `LinkedHashMap`s and lets Jackson write them, so the key order on the
//! wire is the order the code put the keys in. serde_json's own map sorts its keys unless the
//! workspace-wide `preserve_order` feature is on, so this module keeps its own ordered map.
//!
//! Numbers keep the Java type they had: an `int` or `long` writes as an integer, a `double` as a
//! double (`13.0` stays `13.0`), and a null `Integer` as `null`.

use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};

#[derive(Debug, Clone, PartialEq)]
pub enum LlmJson {
    Null,
    Bool(bool),
    Int(i64),
    Double(f64),
    Text(String),
    List(Vec<LlmJson>),
    Map(LlmJsonMap),
    /// A value the client already wrote as canonical JSON. Written back verbatim so a confirmed
    /// model request keeps the exact state the observation bound.
    Raw(String),
}

impl LlmJson {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            LlmJson::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            LlmJson::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// `Number.intValue()` for an integer or a double; `None` for anything else.
    pub fn as_number_int(&self) -> Option<i32> {
        match self {
            LlmJson::Int(value) => Some(*value as i32),
            LlmJson::Double(value) => Some(*value as i32),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[LlmJson]> {
        match self {
            LlmJson::List(values) => Some(values),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&LlmJsonMap> {
        match self {
            LlmJson::Map(map) => Some(map),
            _ => None,
        }
    }
}

impl std::fmt::Display for LlmJson {
    /// The value as Java's `String.valueOf` prints it in a log line: text bare, numbers and
    /// booleans as Java writes them, null as `null`. Lists and maps print as JSON.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LlmJson::Null => formatter.write_str("null"),
            LlmJson::Bool(value) => write!(formatter, "{value}"),
            LlmJson::Int(value) => write!(formatter, "{value}"),
            LlmJson::Double(value) => write!(formatter, "{value:?}"),
            LlmJson::Text(text) => formatter.write_str(text),
            other => match serde_json::to_string(other) {
                Ok(json) => formatter.write_str(&json),
                Err(_) => formatter.write_str("?"),
            },
        }
    }
}

impl From<bool> for LlmJson {
    fn from(value: bool) -> Self {
        LlmJson::Bool(value)
    }
}

impl From<i32> for LlmJson {
    fn from(value: i32) -> Self {
        LlmJson::Int(value as i64)
    }
}

impl From<i64> for LlmJson {
    fn from(value: i64) -> Self {
        LlmJson::Int(value)
    }
}

impl From<f64> for LlmJson {
    fn from(value: f64) -> Self {
        LlmJson::Double(value)
    }
}

impl From<&str> for LlmJson {
    fn from(value: &str) -> Self {
        LlmJson::Text(value.to_string())
    }
}

impl From<String> for LlmJson {
    fn from(value: String) -> Self {
        LlmJson::Text(value)
    }
}

impl From<Option<i32>> for LlmJson {
    fn from(value: Option<i32>) -> Self {
        value.map_or(LlmJson::Null, LlmJson::from)
    }
}

impl From<Vec<LlmJson>> for LlmJson {
    fn from(values: Vec<LlmJson>) -> Self {
        LlmJson::List(values)
    }
}

impl From<LlmJsonMap> for LlmJson {
    fn from(map: LlmJsonMap) -> Self {
        LlmJson::Map(map)
    }
}

impl Serialize for LlmJson {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            LlmJson::Null => serializer.serialize_unit(),
            LlmJson::Bool(value) => serializer.serialize_bool(*value),
            LlmJson::Int(value) => serializer.serialize_i64(*value),
            LlmJson::Double(value) => serializer.serialize_f64(*value),
            LlmJson::Text(text) => serializer.serialize_str(text),
            LlmJson::List(values) => {
                let mut sequence = serializer.serialize_seq(Some(values.len()))?;
                for value in values {
                    sequence.serialize_element(value)?;
                }
                sequence.end()
            }
            LlmJson::Map(map) => map.serialize(serializer),
            LlmJson::Raw(json) => match serde_json::from_str::<serde_json::Value>(json) {
                Ok(value) => value.serialize(serializer),
                Err(_) => serializer.serialize_str(json),
            },
        }
    }
}

/// A `LinkedHashMap<String, Object>`: keys in insertion order, a repeated `put` replaces the
/// value in place.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LlmJsonMap {
    entries: Vec<(String, LlmJson)>,
}

impl LlmJsonMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(&mut self, key: impl Into<String>, value: impl Into<LlmJson>) {
        let key = key.into();
        let value = value.into();
        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&LlmJson> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, value)| value)
    }

    /// The text behind `key`, or `None` when it is missing or not text.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(LlmJson::as_str)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(key, _)| key.as_str())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &LlmJson)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Serialize for LlmJsonMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (key, value) in &self.entries {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

/// Reads the first JSON value of `body`, as Jackson's `ObjectMapper.readTree` does: trailing
/// content after that value is ignored rather than refused.
pub fn read_tree(body: &str) -> Option<serde_json::Value> {
    serde_json::Deserializer::from_str(body)
        .into_iter::<serde_json::Value>()
        .next()
        .and_then(Result::ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_keys_in_insertion_order_and_numbers_with_their_java_type() {
        let mut map = LlmJsonMap::new();
        map.put("z", 1);
        map.put("a", 13.0);
        map.put("m", Option::<i32>::None);
        map.put("z", 2);

        assert_eq!(
            serde_json::to_string(&map).ok().as_deref(),
            Some(r#"{"z":2,"a":13.0,"m":null}"#)
        );
    }

    #[test]
    fn reads_the_first_value_and_ignores_what_follows() {
        assert_eq!(
            read_tree(r#"{"a":1} trailing"#),
            Some(serde_json::json!({"a": 1}))
        );
        assert_eq!(read_tree("not json"), None);
    }
}
