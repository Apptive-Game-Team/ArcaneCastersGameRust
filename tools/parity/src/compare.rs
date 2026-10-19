//! Compares Java and Rust preview recordings.
//!
//! Each recording numbers its objects by first appearance, so the same simulation gives the same
//! ids only when objects are created in the same order. Before comparing, every scenario is
//! renumbered canonically: in each frame the created objects are ordered by type, master and
//! position, then numbered; ids first seen elsewhere (updates, projectiles, events) follow in the
//! order met. Lists whose order comes from collision or iteration order (updates, projectiles,
//! events, effects, gauges) are sorted. Numbers match within an absolute tolerance.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use anyhow::Context;
use serde_json::Value;

pub const DEFAULT_TOLERANCE: f64 = 1e-3;

pub struct Summary {
    pub matched: usize,
    pub mismatched: usize,
}

pub fn compare_directories(
    java: &Path,
    rust: &Path,
    tolerance: f64,
    verbose: bool,
) -> anyhow::Result<Summary> {
    let java_files = recordings(java)?;
    let rust_files = recordings(rust)?;
    let names: BTreeSet<&String> = java_files.keys().chain(rust_files.keys()).collect();
    let mut summary = Summary {
        matched: 0,
        mismatched: 0,
    };
    for name in names {
        let line = match (java_files.get(name), rust_files.get(name)) {
            (Some(java_file), Some(rust_file)) => {
                let java_clip = load(java_file)?;
                let rust_clip = load(rust_file)?;
                compare_clip(&java_clip, &rust_clip, tolerance, verbose)
            }
            (Some(_), None) => Err("no Rust recording".to_string()),
            (None, Some(_)) => Err("no Java recording".to_string()),
            (None, None) => continue,
        };
        match line {
            Ok(note) => {
                summary.matched += 1;
                println!("MATCH    {name}{note}");
            }
            Err(reason) => {
                summary.mismatched += 1;
                println!("MISMATCH {name}: {reason}");
            }
        }
    }
    println!(
        "{} match, {} mismatch (tolerance {tolerance})",
        summary.matched, summary.mismatched
    );
    Ok(summary)
}

fn recordings(directory: &Path) -> anyhow::Result<BTreeMap<String, std::path::PathBuf>> {
    let mut files = BTreeMap::new();
    for entry in
        std::fs::read_dir(directory).with_context(|| format!("reading {}", directory.display()))?
    {
        let path = entry?.path();
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if path.extension().and_then(|extension| extension.to_str()) == Some("json")
            && !stem.starts_with('_')
        {
            files.insert(stem.to_string(), path.clone());
        }
    }
    Ok(files)
}

fn load(path: &Path) -> anyhow::Result<Value> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

/// `Ok(note)` when every scenario matches; the note lists differences in the parameter reads.
fn compare_clip(
    java: &Value,
    rust: &Value,
    tolerance: f64,
    verbose: bool,
) -> Result<String, String> {
    let java_scenarios = scenarios(java);
    let rust_scenarios = scenarios(rust);
    if java_scenarios.len() != rust_scenarios.len() {
        return Err(format!(
            "{} Java scenarios, {} Rust scenarios",
            java_scenarios.len(),
            rust_scenarios.len()
        ));
    }
    let mut notes = Vec::new();
    let mut failures = Vec::new();
    for (java_scenario, rust_scenario) in java_scenarios.iter().zip(&rust_scenarios) {
        let id = java_scenario["id"].as_str().unwrap_or("?").to_string();
        let java_scenario = normalize_scenario(java_scenario);
        let rust_scenario = normalize_scenario(rust_scenario);
        if let Some(note) = parameter_note(&java_scenario, &rust_scenario, tolerance) {
            notes.push(format!("{id}: {note}"));
        }
        if let Err(reason) = compare_scenario(&java_scenario, &rust_scenario, tolerance, verbose) {
            failures.push(format!("scenario {id}: {reason}"));
        }
    }
    if failures.is_empty() {
        Ok(if notes.is_empty() {
            String::new()
        } else {
            format!(" (parameter reads differ: {})", notes.join("; "))
        })
    } else {
        if !notes.is_empty() {
            failures.push(format!("parameter reads differ: {}", notes.join("; ")));
        }
        Err(failures.join(" | "))
    }
}

fn scenarios(clip: &Value) -> Vec<Value> {
    clip["scenarios"].as_array().cloned().unwrap_or_default()
}

fn compare_scenario(
    java: &Value,
    rust: &Value,
    tolerance: f64,
    verbose: bool,
) -> Result<(), String> {
    for key in ["id", "duration", "fixtureTargetIds"] {
        if let Some(difference) = first_difference(&java[key], &rust[key], key, tolerance) {
            return Err(difference);
        }
    }
    let java_frames = java["frames"].as_array().cloned().unwrap_or_default();
    let rust_frames = rust["frames"].as_array().cloned().unwrap_or_default();
    let mut first = None;
    let mut differing = 0;
    let mut details = Vec::new();
    for (index, (java_frame, rust_frame)) in java_frames.iter().zip(&rust_frames).enumerate() {
        if let Some(difference) = first_difference(java_frame, rust_frame, "", tolerance) {
            differing += 1;
            if first.is_none() {
                first = Some(format!(
                    "first diverging frame {index} (t={:.2}s) at {difference}",
                    java_frame["time"].as_f64().unwrap_or(0.0)
                ));
            }
            if verbose && details.len() < 5 {
                details.push(format!("frame {index}: {difference}"));
            }
        }
    }
    if java_frames.len() != rust_frames.len() {
        return Err(format!(
            "{} Java frames, {} Rust frames",
            java_frames.len(),
            rust_frames.len()
        ));
    }
    match first {
        None => Ok(()),
        Some(first) => {
            let mut reason = format!(
                "{first}; {differing} of {} frames differ",
                java_frames.len()
            );
            if verbose {
                reason.push_str(&format!(" [{}]", details.join("; ")));
            }
            Err(reason)
        }
    }
}

fn parameter_note(java: &Value, rust: &Value, tolerance: f64) -> Option<String> {
    let empty = serde_json::Map::new();
    let java_reads = java["parameters"].as_object().unwrap_or(&empty);
    let rust_reads = rust["parameters"].as_object().unwrap_or(&empty);
    let java_only: Vec<&String> = java_reads
        .keys()
        .filter(|key| !rust_reads.contains_key(*key))
        .collect();
    let rust_only: Vec<&String> = rust_reads
        .keys()
        .filter(|key| !java_reads.contains_key(*key))
        .collect();
    let different: Vec<&String> = java_reads
        .iter()
        .filter(|(key, value)| {
            rust_reads
                .get(*key)
                .is_some_and(|other| first_difference(value, other, "", tolerance).is_some())
        })
        .map(|(key, _)| key)
        .collect();
    if java_only.is_empty() && rust_only.is_empty() && different.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    if !java_only.is_empty() {
        parts.push(format!("Java only {java_only:?}"));
    }
    if !rust_only.is_empty() {
        parts.push(format!("Rust only {rust_only:?}"));
    }
    if !different.is_empty() {
        parts.push(format!("different values {different:?}"));
    }
    Some(parts.join(", "))
}

/// The first path where the two values differ, with both values.
fn first_difference(java: &Value, rust: &Value, path: &str, tolerance: f64) -> Option<String> {
    match (java, rust) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (
                a.as_f64().unwrap_or(f64::NAN),
                b.as_f64().unwrap_or(f64::NAN),
            );
            ((a - b).abs() > tolerance).then(|| format!("{path} java={a} rust={b}"))
        }
        (Value::Array(a), Value::Array(b)) => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(difference) =
                    first_difference(x, y, &format!("{path}/{index}"), tolerance)
                {
                    return Some(difference);
                }
            }
            (a.len() != b.len()).then(|| {
                format!(
                    "{path} java has {} entries, rust has {} (java={}, rust={})",
                    a.len(),
                    b.len(),
                    abbreviate(java),
                    abbreviate(rust)
                )
            })
        }
        (Value::Object(a), Value::Object(b)) => {
            let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            for key in keys {
                let child = format!("{path}/{key}");
                match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) => {
                        if let Some(difference) = first_difference(x, y, &child, tolerance) {
                            return Some(difference);
                        }
                    }
                    (Some(x), None) => {
                        return Some(format!("{child} only in java ({})", abbreviate(x)));
                    }
                    (None, Some(y)) => {
                        return Some(format!("{child} only in rust ({})", abbreviate(y)));
                    }
                    (None, None) => {}
                }
            }
            None
        }
        _ => (java != rust)
            .then(|| format!("{path} java={} rust={}", abbreviate(java), abbreviate(rust))),
    }
}

fn abbreviate(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 160 {
        format!("{}...", text.chars().take(160).collect::<String>())
    } else {
        text
    }
}

/// Renumbers the scenario's ids canonically and sorts the order-insensitive lists.
fn normalize_scenario(scenario: &Value) -> Value {
    let mut scenario = scenario.clone();
    let mut ids: HashMap<i64, i64> = HashMap::new();
    let assign = |ids: &mut HashMap<i64, i64>, original: i64| -> i64 {
        let next = ids.len() as i64 + 1;
        *ids.entry(original).or_insert(next)
    };
    if let Some(frames) = scenario["frames"].as_array_mut() {
        for frame in frames.iter_mut() {
            let objects = &mut frame["objects"];
            if let Some(create) = objects["create"].as_array_mut() {
                create.sort_by_key(creation_key);
                for entry in create.iter_mut() {
                    let original = entry["id"].as_i64().unwrap_or(0);
                    entry["id"] = assign(&mut ids, original).into();
                }
            }
            if let Some(update) = objects["update"].as_array_mut() {
                update.sort_by_key(|entry| entry["id"].as_i64().unwrap_or(0));
                for entry in update.iter_mut() {
                    let original = entry["id"].as_i64().unwrap_or(0);
                    entry["id"] = assign(&mut ids, original).into();
                    for key in ["effects", "gauges"] {
                        if let Some(list) = entry[key].as_array_mut() {
                            list.sort_by_key(|item| item.to_string());
                        }
                    }
                }
                update.sort_by_key(|entry| entry["id"].as_i64().unwrap_or(0));
            }
            if let Some(projectiles) = objects["projectile"].as_array_mut() {
                for projectile in projectiles.iter_mut() {
                    for end in ["start", "end"] {
                        if let Some(original) = projectile[end]["id"].as_i64() {
                            projectile[end]["id"] = assign(&mut ids, original).into();
                        }
                    }
                }
                projectiles.sort_by_key(|item| item.to_string());
            }
            if let Some(events) = frame["events"].as_array_mut() {
                for event in events.iter_mut() {
                    for key in ["actorId", "targetId"] {
                        let original = event[key].as_i64().unwrap_or(0);
                        event[key] = assign(&mut ids, original).into();
                    }
                }
                events.sort_by_key(|item| item.to_string());
            }
        }
    }
    if let Some(targets) = scenario["fixtureTargetIds"].as_array_mut() {
        let mut renumbered: Vec<i64> = targets
            .iter()
            .filter_map(Value::as_i64)
            .filter_map(|original| ids.get(&original).copied())
            .collect();
        renumbered.sort_unstable();
        *targets = renumbered.into_iter().map(Value::from).collect();
    }
    scenario
}

/// Created objects in one frame, ordered by what they are rather than by id.
fn creation_key(entry: &Value) -> (String, String, i64, i64, i64, i64) {
    let rounded =
        |axis: &str| (entry["position"][axis].as_f64().unwrap_or(0.0) * 100.0).round() as i64;
    (
        entry["type"].as_str().unwrap_or_default().to_string(),
        entry["master"].as_str().unwrap_or_default().to_string(),
        rounded("x"),
        rounded("y"),
        rounded("z"),
        entry["id"].as_i64().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn clip(create: Value, events: Value, x: f64) -> Value {
        json!({
            "scenarios": [{
                "id": "s", "duration": 1.0, "fixtureTargetIds": [2],
                "parameters": {"a.b": 1.0},
                "frames": [{
                    "time": 0.0,
                    "objects": {"create": create, "update": [{"id": 2, "position": {"x": x}, "effects": [], "gauges": []}], "projectile": []},
                    "events": events
                }]
            }]
        })
    }

    #[test]
    fn ignores_creation_order_and_small_float_differences() {
        let java = clip(
            json!([{"id": 1, "type": "A", "master": "LeftPlayer", "position": {"x": 1.0, "y": 0.0, "z": 5.0}},
                   {"id": 2, "type": "B", "master": "RightPlayer", "position": {"x": 7.0, "y": 0.0, "z": 5.0}}]),
            json!([{"type": "hit", "actorId": 1, "targetId": 2}]),
            7.0,
        );
        let rust = clip(
            json!([{"id": 2, "type": "B", "master": "RightPlayer", "position": {"x": 7.0, "y": 0.0, "z": 5.0}},
                   {"id": 1, "type": "A", "master": "LeftPlayer", "position": {"x": 1.0, "y": 0.0, "z": 5.0}}]),
            json!([{"type": "hit", "actorId": 1, "targetId": 2}]),
            7.0004,
        );
        // Rust numbered B first, so remap Rust's ids to the same objects.
        let rust = {
            let mut rust = rust;
            rust["scenarios"][0]["frames"][0]["objects"]["create"][0]["id"] = 1.into();
            rust["scenarios"][0]["frames"][0]["objects"]["create"][1]["id"] = 2.into();
            rust["scenarios"][0]["frames"][0]["events"][0] =
                json!({"type": "hit", "actorId": 2, "targetId": 1});
            rust["scenarios"][0]["frames"][0]["objects"]["update"][0]["id"] = 1.into();
            rust["scenarios"][0]["fixtureTargetIds"] = json!([1]);
            rust
        };
        assert_eq!(
            compare_clip(&java, &rust, DEFAULT_TOLERANCE, false),
            Ok(String::new())
        );
    }

    #[test]
    fn reports_the_first_diverging_frame() {
        let java = clip(json!([]), json!([]), 7.0);
        let rust = clip(json!([]), json!([]), 7.5);
        let reason = compare_clip(&java, &rust, DEFAULT_TOLERANCE, false).unwrap_err();
        assert!(reason.contains("first diverging frame 0"), "{reason}");
        assert!(
            reason.contains("/objects/update/0/position/x java=7 rust=7.5"),
            "{reason}"
        );
    }
}
