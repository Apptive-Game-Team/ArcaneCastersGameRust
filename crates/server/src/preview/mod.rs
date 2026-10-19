//! `J/preview/**`: server-generated magic previews.
//!
//! Java's `PreviewConstruction` (reflective re-creation of each magic and prefab initializer
//! with the capture's parameters) has no counterpart: Rust implementations are stateless and
//! read the parameters from the capture's context. `PreviewCompressionConfiguration` (gzip for
//! `application/json` responses of 1 KiB and more) is a server-wide setting and belongs to the
//! router.

pub mod magic_preview_controller;
pub mod magic_preview_service;
pub mod preview_capture;
pub mod preview_parameters;
pub mod preview_properties;
pub mod preview_recorder;
pub mod remaining_preview_scenarios;
pub mod representative_preview_scenarios;

use std::collections::BTreeMap;
use std::sync::Arc;

use ac_data::PgPool;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use tokio::runtime::Handle;

use crate::app_state::AppHooks;
use magic_preview_controller::MagicPreviewController;
use magic_preview_service::{MagicPreviewService, PreviewInputSource, PreviewMagicSource};
use preview_properties::PreviewProperties;
use preview_recorder::PreviewRecorder;

/// `ParameterRepository.snapshot()` over the database, for the preview worker thread.
pub struct DatabasePreviewInputs {
    pool: PgPool,
    handle: Handle,
}

impl DatabasePreviewInputs {
    pub fn new(pool: PgPool, handle: Handle) -> Self {
        Self { pool, handle }
    }
}

impl PreviewInputSource for DatabasePreviewInputs {
    /// Blocks on the runtime; called only from the preview worker thread.
    fn snapshot(&self) -> anyhow::Result<BTreeMap<String, f64>> {
        Ok(self
            .handle
            .block_on(ac_data::game::parameter_repository::snapshot(&self.pool))?)
    }
}

/// The production service: the standard prefab initializers and magic beans, the parsed magics,
/// and the `preview.*` limits. Call [`MagicPreviewService::warm_up`] once the server is ready.
pub fn build_service(
    inputs: Arc<dyn PreviewInputSource>,
    parser: Arc<dyn PreviewMagicSource>,
    limits: PreviewProperties,
) -> MagicPreviewService {
    let recorder = PreviewRecorder::new(
        Arc::new(PrefabProvider::standard()),
        Arc::new(MagicRegistry::standard()),
        limits.clone(),
    );
    MagicPreviewService::new(inputs, parser, Arc::new(recorder), limits)
}

/// Serves `service` on `/api/server/magic-previews`.
pub fn install(hooks: &mut AppHooks, service: MagicPreviewService) {
    hooks.magic_preview = Arc::new(MagicPreviewController::new(service));
}
