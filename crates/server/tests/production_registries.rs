//! The registries the server builds (`MagicRegistry::standard`, `PrefabProvider::standard`)
//! against the rows the database holds.
//!
//! The row lists under `tests/fixtures/database/` come from replaying every
//! ArcaneCastersDatabase migration into an empty Postgres; `tools/smoke/refresh-registry-fixtures.sh`
//! regenerates them. A magic row with no bean is skipped at startup with
//! `[Magic:Loading] magic (<name>) bean is not available`, and a prefab type with no initializer
//! drops the object it should have built, so both are gaps a player would notice.

use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;

/// Rows Java (`deploy`, commit 2c191012) has no bean for either. Java skips them at startup with
/// the same warning, so the port does too.
const MAGICS_WITHOUT_A_JAVA_BEAN: [&str; 2] = ["pve_nature_slime_nest", "water_slime_nest"];

/// Rows whose bean Java added on `dev` after the reference commit (`4f019bbb` arcane infantry and
/// crater carrier; bean shooter). Port them with the Java change that brings them to `deploy`,
/// then delete them here.
const MAGICS_AFTER_THE_REFERENCE: [&str; 3] = ["arcane_infantry", "bean_shooter", "crater_carrier"];

/// Scenario prefab types Java added on `dev` after the reference commit (`2f0bc0a8` corrupted
/// spirits; the brick golem of the fortress adventure).
const PREFAB_TYPES_AFTER_THE_REFERENCE: [&str; 3] = [
    "PveBrickGolem",
    "PveCorruptedVineSpirit",
    "PveCorruptedWindSpirit",
];

fn rows(fixture: &str) -> Vec<&str> {
    fixture
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

#[test]
fn every_magic_row_has_a_registered_bean() {
    let registry = MagicRegistry::standard();
    let names = rows(include_str!("fixtures/database/magic_names.txt"));
    assert!(!names.is_empty());

    let missing: Vec<&str> = names
        .into_iter()
        .filter(|name| !registry.contains_bean(name))
        .collect();

    let mut expected: Vec<&str> = MAGICS_WITHOUT_A_JAVA_BEAN
        .into_iter()
        .chain(MAGICS_AFTER_THE_REFERENCE)
        .collect();
    expected.sort_unstable();
    // Equal, not a subset: a bean ported later must leave the known-gap lists too.
    assert_eq!(missing, expected, "magics rows with no bean");
}

#[test]
fn every_scenario_prefab_type_has_an_initializer() {
    let provider = PrefabProvider::standard();
    let names = rows(include_str!("fixtures/database/pve_prefab_types.txt"));
    assert!(!names.is_empty());

    let unknown: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| PrefabType::value_of(name).is_none())
        .collect();
    assert_eq!(
        unknown, PREFAB_TYPES_AFTER_THE_REFERENCE,
        "prefab types the enum lacks"
    );

    let missing: Vec<&str> = names
        .into_iter()
        .filter(|name| PrefabType::value_of(name).is_some_and(|t| !provider.contains(t)))
        .collect();
    assert!(
        missing.is_empty(),
        "scenario prefab types with no initializer: {missing:?}"
    );
}

/// Every `PrefabType` a magic, a mob or a scenario can name has an initializer, as every Java
/// enum constant has a bean.
#[test]
fn every_prefab_type_has_an_initializer() {
    let provider = PrefabProvider::standard();

    let missing: Vec<PrefabType> = PrefabType::VALUES
        .into_iter()
        .filter(|prefab_type| !provider.contains(*prefab_type))
        .collect();

    assert!(
        missing.is_empty(),
        "prefab types with no initializer: {missing:?}"
    );
}
