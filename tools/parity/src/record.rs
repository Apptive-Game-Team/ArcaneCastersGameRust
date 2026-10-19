//! Records every Rust preview headless, the way the Java parity export does.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ac_game_server::preview::preview_properties::PreviewProperties;
use ac_game_server::preview::preview_recorder::PreviewRecorder;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use anyhow::Context;

/// Writes `<out>/<magic>.json` for every magic listed in `magics_file`; returns how many failed.
pub fn record_all(
    inputs_file: &Path,
    magics_file: &Path,
    out: &Path,
    seed: i64,
) -> anyhow::Result<usize> {
    let inputs: BTreeMap<String, f64> = serde_json::from_str(
        &std::fs::read_to_string(inputs_file)
            .with_context(|| format!("reading {}", inputs_file.display()))?,
    )?;
    let registry = MagicRegistry::standard();
    let mut magics = BTreeMap::new();
    let names = std::fs::read_to_string(magics_file)
        .with_context(|| format!("reading {}", magics_file.display()))?;
    for (index, name) in names.lines().filter(|name| !name.is_empty()).enumerate() {
        let Some(implementation) = registry.get_bean(name) else {
            println!("UNREGISTERED {name}");
            continue;
        };
        magics.insert(
            name.to_string(),
            Arc::new(BoundMagic::new(
                index as i64 + 1,
                name,
                ElementType::None,
                implementation,
            )),
        );
    }
    let recorder = PreviewRecorder::new(
        Arc::new(PrefabProvider::standard()),
        Arc::new(registry),
        PreviewProperties {
            max_objects: 512,
            max_ticks: 600,
            max_clip_bytes: 4 * 1024 * 1024,
        },
    )
    .with_rng_seed(seed);
    std::fs::create_dir_all(out)?;
    let mut failures = 0;
    for name in magics.keys() {
        match recorder.record(name, &inputs, &magics) {
            Ok(clip) => {
                std::fs::write(out.join(format!("{name}.json")), serde_json::to_vec(&clip)?)?;
            }
            Err(failure) => {
                failures += 1;
                println!("FAILED {name}: {failure}");
            }
        }
    }
    println!(
        "recorded {} of {} magics into {}",
        magics.len() - failures,
        magics.len(),
        out.display()
    );
    Ok(failures)
}
