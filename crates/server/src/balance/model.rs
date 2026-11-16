use std::collections::{BTreeMap, HashSet};

use ac_sim::game::domain::magic::parser::database_magic_parser::{MagicCatalog, MagicCatalogError};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::dto::Master;
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub fn engine_source_hash() -> String {
    let mut hash = Sha256::new();
    hash.update(include_str!("model.rs"));
    hash.update(include_str!("runner.rs"));
    hash.update(include_str!("../preview/preview_parameters.rs"));
    format!("{:x}", hash.finalize())
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub source: String,
    pub values: BTreeMap<String, f64>,
    pub magics: Vec<MagicInfoDto>,
}

impl Snapshot {
    pub fn hash(&self) -> Result<String> {
        Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(self)?)))
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.source.trim().is_empty(),
            "snapshot source is required"
        );
        ensure!(self.values.len() <= 10_000, "too many parameters");
        for (key, value) in &self.values {
            validate_value(key, *value)?;
        }
        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        for magic in &self.magics {
            let id = magic
                .id
                .ok_or_else(|| anyhow::anyhow!("magic id missing"))?;
            let name = magic.name.as_deref().unwrap_or_default();
            ensure!(
                id > 0 && ids.insert(id) && !name.is_empty() && names.insert(name),
                "duplicate/invalid magic"
            );
        }
        Ok(())
    }
}

impl MagicCatalog for Snapshot {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        self.magics.clone()
    }
    fn find_user_magic_ids(&self, _: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        Ok(self.magics.iter().filter_map(|m| m.id).collect())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Patch {
    pub id: String,
    pub label: String,
    pub question: String,
    pub metric: String,
    pub overrides: BTreeMap<String, f64>,
    pub scenarios: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fixture {
    pub prefab: PrefabType,
    pub side: Master,
    pub position: Vector3,
}

#[derive(Clone, Deserialize, Serialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cast {
    pub tick: u32,
    pub side: Master,
    pub magic: String,
    pub position: Vector3,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub label: String,
    pub question: String,
    pub duration_ticks: u32,
    pub starting_mana: i32,
    #[serde(default)]
    pub fixtures: Vec<Fixture>,
    pub casts: Vec<Cast>,
    pub allowed_magics: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Suite {
    pub scenarios: Vec<Scenario>,
    pub patches: Vec<Patch>,
    pub seeds: Vec<i64>,
}

pub fn validate_position(p: Vector3) -> Result<()> {
    ensure!(
        p.x.is_finite()
            && p.y.is_finite()
            && p.z.is_finite()
            && p.y == 0.0
            && (0.0..=18.0).contains(&p.x)
            && (0.0..=10.0).contains(&p.z),
        "invalid field position"
    );
    Ok(())
}

pub fn validate_value(key: &str, value: f64) -> Result<()> {
    ensure!(
        key.contains('.') && value.is_finite() && value.abs() <= 10_000_000.0,
        "invalid parameter: {key}"
    );
    ensure!(
        !key.ends_with("interval") || value > 0.0,
        "interval must be positive: {key}"
    );
    ensure!(
        !key.ends_with("mana_cost") || (value >= 0.0 && value.fract() == 0.0),
        "invalid mana cost: {key}"
    );
    ensure!(
        !key.ends_with(".hp") || (value > 0.0 && value.fract() == 0.0),
        "invalid hp: {key}"
    );
    Ok(())
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

impl Suite {
    pub fn validate(&self, snapshot: &Snapshot) -> Result<()> {
        snapshot.validate()?;
        ensure!(
            !self.patches.is_empty() && self.patches.len() <= 32,
            "invalid patch count"
        );
        ensure!(
            !self.scenarios.is_empty() && self.scenarios.len() <= 100,
            "invalid scenario count"
        );
        ensure!(
            !self.seeds.is_empty() && self.seeds.len() <= 100,
            "invalid seed count"
        );
        let mut ids = HashSet::new();
        for s in &self.scenarios {
            ensure!(
                valid_id(&s.id) && ids.insert(s.id.clone()),
                "duplicate/empty scenario id"
            );
            ensure!(
                (1..=2400).contains(&s.duration_ticks)
                    && s.fixtures.len() <= 100
                    && s.casts.len() <= 256,
                "scenario limit exceeded"
            );
            ensure!(
                s.starting_mana >= 0
                    && f64::from(s.starting_mana)
                        <= *snapshot.values.get("player.max_mana").unwrap_or(&0.0),
                "invalid starting mana"
            );
            for f in &s.fixtures {
                ensure!(
                    f.side != Master::None
                        && f.prefab != PrefabType::Player
                        && f.prefab != PrefabType::Wall,
                    "invalid fixture"
                );
                validate_position(f.position)?;
            }
            ensure!(!s.allowed_magics.is_empty(), "no allowed magics");
            for name in &s.allowed_magics {
                ensure!(
                    snapshot
                        .magics
                        .iter()
                        .any(|m| m.name.as_ref() == Some(name)),
                    "unknown magic: {name}"
                );
                for parameter in ["mana_cost", "range"] {
                    ensure!(
                        snapshot.values.contains_key(&format!("{name}.{parameter}")),
                        "missing cast parameter: {name}.{parameter}"
                    );
                }
            }
            for c in &s.casts {
                ensure!(
                    c.tick < s.duration_ticks
                        && c.side != Master::None
                        && s.allowed_magics.contains(&c.magic),
                    "invalid scheduled cast"
                );
                validate_position(c.position)?;
            }
        }
        let mut patches = HashSet::new();
        for p in &self.patches {
            ensure!(
                p.id != "baseline" && valid_id(&p.id) && patches.insert(&p.id),
                "invalid patch id"
            );
            ensure!(
                !p.overrides.is_empty() && !p.scenarios.is_empty(),
                "empty patch"
            );
            for (key, value) in &p.overrides {
                validate_value(key, *value)?;
                ensure!(snapshot.values.contains_key(key), "unknown override: {key}");
                ensure!(snapshot.values[key] != *value, "unchanged override: {key}");
            }
            for id in &p.scenarios {
                ensure!(ids.contains(id), "unknown patch scenario: {id}");
            }
        }
        Ok(())
    }

    pub fn scenario(&self, id: &str) -> Result<Scenario> {
        self.scenarios
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("unknown scenario"))
    }

    pub fn patch(&self, id: &str) -> Result<Option<Patch>> {
        if id == "baseline" {
            return Ok(None);
        }
        match self.patches.iter().find(|p| p.id == id) {
            Some(patch) => Ok(Some(patch.clone())),
            None => bail!("unknown patch"),
        }
    }
}
