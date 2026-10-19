//! Port of `J/game/domain/Parameters.java`, with the lookup contract of
//! `J/game/service/ParameterService.java` as the [`ParameterSource`] trait.

use std::collections::HashMap;
use std::sync::Arc;

use thiserror::Error;

use super::parameter::{GameObjectKey, GameObjectParameters, ParameterKey};

/// Where parameter values come from. `ac-data` implements it over the database
/// (`ParameterService`: lower-cases the object name, caches hits and misses, `invalidate` clears
/// it); tests use [`MapParameterSource`]. Shared by every session, so `Send + Sync`.
pub trait ParameterSource: Send + Sync {
    /// The value of `parameter` for `game_object`, or `None` when the database has no row.
    fn find_value(&self, game_object: &str, parameter: &str) -> Option<f64>;

    /// `getValueOrDefault`. A source that records or validates what it hands out (the preview
    /// capture's parameters) overrides it to see the fallback too.
    fn value_or_default(&self, game_object: &str, parameter: &str, default_value: f64) -> f64 {
        self.find_value(game_object, parameter)
            .unwrap_or(default_value)
    }

    /// Checks an integer `GameObjectParameters` read after the cast. The preview capture rejects
    /// an interval that truncates to zero; ordinary sources accept every value.
    fn validate_int_value(&self, _parameter: &str, value: i32) -> i32 {
        value
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("Parameter not found: {game_object}, {parameter}")]
pub struct ParameterNotFound {
    pub game_object: String,
    pub parameter: String,
}

/// A game object or parameter name: a `&str` as the database spells it, or a key enum.
pub trait DbName {
    fn db_name(&self) -> &str;
}

impl DbName for str {
    fn db_name(&self) -> &str {
        self
    }
}

impl DbName for &str {
    fn db_name(&self) -> &str {
        self
    }
}

impl DbName for String {
    fn db_name(&self) -> &str {
        self
    }
}

impl DbName for GameObjectKey {
    fn db_name(&self) -> &str {
        GameObjectKey::db_name(*self)
    }
}

impl DbName for ParameterKey {
    fn db_name(&self) -> &str {
        ParameterKey::db_name(*self)
    }
}

/// The parameter table as the simulation sees it. Cheap to clone.
#[derive(Clone)]
pub struct Parameters {
    source: Arc<dyn ParameterSource>,
}

impl Parameters {
    pub fn new(source: Arc<dyn ParameterSource>) -> Self {
        Self { source }
    }

    /// A `Parameters` backed by an empty table: every `get_value` panics, every
    /// `get_value_or_default` returns its default.
    pub fn empty() -> Self {
        Self::new(Arc::new(MapParameterSource::new()))
    }

    pub fn object(&self, game_object: GameObjectKey) -> GameObjectParameters<'_> {
        GameObjectParameters::new(game_object, self)
    }

    /// `getValue`. Panics with Java's message when the row is missing: Java throws
    /// `IllegalArgumentException`, which the caller's isolation boundary (object creation, the
    /// component update, the session) catches.
    pub fn get_value(&self, game_object: impl DbName, parameter: impl DbName) -> f64 {
        match self.try_get_value(game_object, parameter) {
            Ok(value) => value,
            Err(error) => panic!("{error}"),
        }
    }

    /// `getValue` without the panic.
    pub fn try_get_value(
        &self,
        game_object: impl DbName,
        parameter: impl DbName,
    ) -> Result<f64, ParameterNotFound> {
        let (game_object, parameter) = (game_object.db_name(), parameter.db_name());
        self.source
            .find_value(game_object, parameter)
            .ok_or_else(|| ParameterNotFound {
                game_object: game_object.to_owned(),
                parameter: parameter.to_owned(),
            })
    }

    pub fn get_value_or_default(
        &self,
        game_object: impl DbName,
        parameter: impl DbName,
        default_value: f64,
    ) -> f64 {
        self.source
            .value_or_default(game_object.db_name(), parameter.db_name(), default_value)
    }

    /// See [`ParameterSource::validate_int_value`].
    pub fn validate_int_value(&self, parameter: impl DbName, value: i32) -> i32 {
        self.source.validate_int_value(parameter.db_name(), value)
    }
}

/// An in-memory [`ParameterSource`]. Object names are lower-cased on the way in and on lookup,
/// as `ParameterService` does.
#[derive(Debug, Clone, Default)]
pub struct MapParameterSource {
    values: HashMap<String, HashMap<String, f64>>,
}

impl MapParameterSource {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, game_object: &str, parameter: &str, value: f64) {
        self.values
            .entry(game_object.to_lowercase())
            .or_default()
            .insert(parameter.to_owned(), value);
    }

    pub fn with(mut self, game_object: &str, parameter: &str, value: f64) -> Self {
        self.insert(game_object, parameter, value);
        self
    }

    pub fn len(&self) -> usize {
        self.values.values().map(HashMap::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Loads the `parameter_values` inserts of a Java test fixture
    /// (`src/test/resources/sql/component_*.sql`). The fixtures use two shapes:
    ///
    /// - a plain insert that names its parameter with `p.name = '...'`, its objects with
    ///   `go.name = '...'` or `go.name IN (...)`, and its value as the third column of
    ///   `SELECT go.id, p.id, <value>`;
    /// - a `WITH` statement whose `VALUES` list of `('object', 'parameter', value)` rows ends in
    ///   `AS seed(game_object_name, parameter_name, parameter_value)`.
    ///
    /// Inserts into other tables are skipped. A row that already exists keeps its first value, as
    /// the fixture's `NOT EXISTS` guard does.
    pub fn load_fixture_sql(&mut self, sql: &str) -> Result<usize, FixtureError> {
        const SEED_ROWS: &str = ") AS seed(game_object_name, parameter_name, parameter_value)";
        let mut loaded = 0;
        for statement in sql.split(';') {
            if !statement.contains("INSERT INTO parameter_values") {
                continue;
            }
            if let Some(end) = statement.find(SEED_ROWS) {
                let rows = &statement[..end];
                let rows = rows
                    .rfind("VALUES")
                    .map(|start| &rows[start + "VALUES".len()..])
                    .ok_or_else(|| FixtureError::new("seed rows", statement))?;
                for row in rows.split('(').skip(1) {
                    let row = row.split(')').next().unwrap_or_default();
                    let columns: Vec<&str> = row.split(',').map(str::trim).collect();
                    let [object, parameter, value] = columns[..] else {
                        return Err(FixtureError::new("seed row", statement));
                    };
                    let value: f64 = value
                        .parse()
                        .map_err(|_| FixtureError::new("value", statement))?;
                    loaded += self.insert_first(
                        object.trim_matches('\''),
                        parameter.trim_matches('\''),
                        value,
                    );
                }
                continue;
            }
            let value = between(statement, "SELECT go.id, p.id,", "\n")
                .map(str::trim)
                .ok_or_else(|| FixtureError::new("value", statement))?;
            let value: f64 = value
                .parse()
                .map_err(|_| FixtureError::new("value", statement))?;
            let parameter = between(statement, "p.name = '", "'")
                .ok_or_else(|| FixtureError::new("parameter", statement))?;
            let objects: Vec<&str> = if let Some(single) = between(statement, "go.name = '", "'") {
                vec![single]
            } else {
                between(statement, "go.name IN (", ")")
                    .ok_or_else(|| FixtureError::new("game object", statement))?
                    .split(',')
                    .map(|name| name.trim().trim_matches('\''))
                    .collect()
            };
            for object in objects {
                loaded += self.insert_first(object, parameter, value);
            }
        }
        Ok(loaded)
    }

    fn insert_first(&mut self, game_object: &str, parameter: &str, value: f64) -> usize {
        let row = self.values.entry(game_object.to_lowercase()).or_default();
        if row.contains_key(parameter) {
            return 0;
        }
        row.insert(parameter.to_owned(), value);
        1
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("cannot read the {field} of a parameter_values insert: {statement}")]
pub struct FixtureError {
    pub field: &'static str,
    pub statement: String,
}

impl FixtureError {
    fn new(field: &'static str, statement: &str) -> Self {
        Self {
            field,
            statement: statement.trim().to_owned(),
        }
    }
}

impl ParameterSource for MapParameterSource {
    fn find_value(&self, game_object: &str, parameter: &str) -> Option<f64> {
        self.values
            .get(&game_object.to_lowercase())
            .and_then(|row| row.get(parameter))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_value_reads_keys_and_names_alike() {
        let parameters = Parameters::new(Arc::new(
            MapParameterSource::new().with("game", "duration", 180_000.0),
        ));
        assert_eq!(
            parameters.get_value(GameObjectKey::Game, ParameterKey::Duration),
            180_000.0
        );
        assert_eq!(parameters.get_value("GAME", "duration"), 180_000.0);
        assert_eq!(
            parameters
                .object(GameObjectKey::Game)
                .long_value(ParameterKey::Duration),
            180_000
        );
        assert_eq!(parameters.get_value_or_default("game", "missing", 3.0), 3.0);
        assert_eq!(
            parameters
                .try_get_value("game", "missing")
                .unwrap_err()
                .to_string(),
            "Parameter not found: game, missing"
        );
    }

    #[test]
    #[should_panic(expected = "Parameter not found: fire_slime, hp")]
    fn get_value_panics_on_a_missing_row() {
        Parameters::empty().get_value("fire_slime", "hp");
    }

    #[test]
    fn loads_both_insert_shapes_of_the_java_fixture() {
        let sql = "INSERT INTO parameters(name)\nSELECT 'mass'\nWHERE NOT EXISTS (SELECT 1);\n\n\
            INSERT INTO parameter_values(game_object_id, parameter_id, value)\n\
            SELECT go.id, p.id, 0.5\nFROM game_objects go\nJOIN parameters p ON p.name = 'radius'\n\
            WHERE go.name IN ('ember_spirit', 'seed_spirit')\n  AND NOT EXISTS (SELECT 1);\n\n\
            INSERT INTO parameter_values(game_object_id, parameter_id, value)\n\
            SELECT go.id, p.id, -3\nFROM game_objects go\nJOIN parameters p ON p.name = 'push_force'\n\
            WHERE go.name = 'wind_totem'\n  AND NOT EXISTS (SELECT 1);\n";
        let mut source = MapParameterSource::new();
        assert_eq!(source.load_fixture_sql(sql), Ok(3));
        assert_eq!(source.find_value("seed_spirit", "radius"), Some(0.5));
        assert_eq!(source.find_value("wind_totem", "push_force"), Some(-3.0));
    }
}
