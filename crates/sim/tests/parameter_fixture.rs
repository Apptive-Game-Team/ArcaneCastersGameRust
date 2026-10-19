//! Loads the Java test fixtures (`src/test/resources/sql/component_*.sql`) into a
//! `MapParameterSource`, as AGENTS.md asks tests to do instead of copying values by hand.
//!
//! The fixtures live in the Java reference checkout, outside this repository. Set
//! `AC_JAVA_REFERENCE` to the checkout; without it the default local path is tried, and the test
//! passes without checking anything when neither exists (CI has no Java checkout).

use std::path::PathBuf;

use ac_sim::game::domain::parameters::{MapParameterSource, ParameterSource};

const DEFAULT_JAVA_REFERENCE: &str =
    "/home/yunseong/dev/arcane-casters/.worktrees/game/java-reference";

fn fixture_dir() -> Option<PathBuf> {
    let root = std::env::var("AC_JAVA_REFERENCE").unwrap_or_else(|_| DEFAULT_JAVA_REFERENCE.into());
    let dir = PathBuf::from(root).join("src/test/resources/sql");
    dir.is_dir().then_some(dir)
}

#[test]
fn loads_every_parameter_value_of_the_java_fixtures() {
    let Some(dir) = fixture_dir() else {
        eprintln!("Java reference checkout not found; skipping");
        return;
    };
    let mut source = MapParameterSource::new();
    for name in [
        "component_parameters.sql",
        "component_prefab_parameters.sql",
    ] {
        let sql = std::fs::read_to_string(dir.join(name)).expect("fixture is readable");
        let loaded = source.load_fixture_sql(&sql).expect("fixture parses");
        assert!(loaded > 0, "{name} has parameter values");
    }

    assert_eq!(
        source.find_value("chicken_commando", "fall_gravity"),
        Some(3.0)
    );
    assert_eq!(source.find_value("wind_totem", "push_force"), Some(3.0));
    assert_eq!(source.find_value("seed_spirit", "radius"), Some(0.5));
    assert_eq!(source.find_value("tide_call", "speed"), Some(4.5));
    assert_eq!(
        source.find_value("towerback", "sub_attack_range"),
        Some(1.15)
    );
}
