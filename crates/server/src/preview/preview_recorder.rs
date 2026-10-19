//! Port of `J/preview/PreviewRecorder.java`: records one magic with the scenario registry that
//! owns it.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::util::panics::panic_message;

use super::preview_capture::{PreviewCancelled, PreviewClip, PreviewSetup};
use super::preview_properties::PreviewProperties;
use super::remaining_preview_scenarios::RemainingPreviewScenarios;
use super::representative_preview_scenarios::RepresentativePreviewScenarios;

pub const REPRESENTATIVE: [&str; 21] = [
    "fire_shot",
    "rock_golem",
    "wind_spirit",
    "towerback",
    "healing_totem",
    "lightning_explosion",
    "sand_storm",
    "frenzy_totem",
    "earth_call",
    "water_shot",
    "lightning_shot",
    "wind_blade",
    "rock_rolling",
    "fire_drop",
    "wind_drop",
    "water_explosion",
    "wind_explosion",
    "rock_blast",
    "mini_rock_swarm",
    "thunder_bird_swarm",
    "water_slime_swarm",
];

/// Why a recording produced nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PreviewFailure {
    /// The worker was told to stop (Java's `CancellationException`).
    #[error("preview generation cancelled")]
    Cancelled,
    /// The simulation or a capture guard failed; the message stays in server diagnostics.
    #[error("{0}")]
    Failed(String),
}

#[derive(Clone)]
pub struct PreviewRecorder {
    prefabs: Arc<PrefabProvider>,
    registry: Arc<MagicRegistry>,
    limits: PreviewProperties,
    rng_seed: Option<i64>,
}

impl PreviewRecorder {
    /// `PreviewRecorder(initializers, limits)`, with the magic beans the scenario registries
    /// construct directly.
    pub fn new(
        prefabs: Arc<PrefabProvider>,
        registry: Arc<MagicRegistry>,
        limits: PreviewProperties,
    ) -> Self {
        Self {
            prefabs,
            registry,
            limits,
            rng_seed: None,
        }
    }

    /// Seeds every capture's RNG, so two recordings of the same inputs are identical. Production
    /// leaves it unseeded, as Java does.
    pub fn with_rng_seed(mut self, seed: i64) -> Self {
        self.rng_seed = Some(seed);
        self
    }

    pub fn record(
        &self,
        name: &str,
        inputs: &BTreeMap<String, f64>,
        magics: &BTreeMap<String, Arc<BoundMagic>>,
    ) -> Result<PreviewClip, PreviewFailure> {
        self.record_cancellable(name, inputs, magics, None)
    }

    pub fn record_cancellable(
        &self,
        name: &str,
        inputs: &BTreeMap<String, f64>,
        magics: &BTreeMap<String, Arc<BoundMagic>>,
        cancel: Option<&AtomicBool>,
    ) -> Result<PreviewClip, PreviewFailure> {
        let setup = PreviewSetup {
            inputs,
            prefabs: &self.prefabs,
            magics,
            registry: &self.registry,
            limits: &self.limits,
            rng_seed: self.rng_seed,
            cancel,
        };
        let recorded = catch_unwind(AssertUnwindSafe(|| {
            let mut clips = if REPRESENTATIVE.contains(&name) {
                RepresentativePreviewScenarios::new(name, &setup).capture_all()
            } else {
                RemainingPreviewScenarios::new(name, &setup).capture_all()
            };
            match clips.remove(name) {
                Some(clip) if !clip.scenarios.is_empty() => clip,
                _ => panic!("No preview scenario registered for {name}"),
            }
        }));
        recorded.map_err(|payload| {
            if payload.is::<PreviewCancelled>() {
                PreviewFailure::Cancelled
            } else {
                PreviewFailure::Failed(panic_message(payload.as_ref()))
            }
        })
    }
}
