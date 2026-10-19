//! Port of `J/preview/MagicPreviewService.java`: generates every magic's recording on one
//! background worker, publishes the catalog when a generation completes, and starts over when an
//! admin edit invalidates the inputs.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use ac_protocol::preview::preview_catalog::{Entry, PreviewCatalog};
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::util::panics::panic_message;
use sha2::{Digest, Sha256};
use tracing::{error, warn};

use super::preview_properties::PreviewProperties;
use super::preview_recorder::{PreviewFailure, PreviewRecorder};
use crate::game::service::cache_invalidation::CacheInvalidation;

/// `ParameterRepository.snapshot()`: one internally consistent input set.
pub trait PreviewInputSource: Send + Sync {
    fn snapshot(&self) -> anyhow::Result<BTreeMap<String, f64>>;
}

/// `DatabaseMagicParser.getAllMagics()`.
pub trait PreviewMagicSource: Send + Sync {
    fn get_all_magics(&self) -> Vec<Arc<BoundMagic>>;
}

impl PreviewMagicSource for DatabaseMagicParser {
    fn get_all_magics(&self) -> Vec<Arc<BoundMagic>> {
        DatabaseMagicParser::get_all_magics(self)
    }
}

/// `PreviewRecorder.record` followed by the JSON encoding the service does.
pub trait PreviewClipRecorder: Send + Sync {
    fn record(
        &self,
        name: &str,
        inputs: &BTreeMap<String, f64>,
        magics: &BTreeMap<String, Arc<BoundMagic>>,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, PreviewFailure>;
}

impl PreviewClipRecorder for PreviewRecorder {
    fn record(
        &self,
        name: &str,
        inputs: &BTreeMap<String, f64>,
        magics: &BTreeMap<String, Arc<BoundMagic>>,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, PreviewFailure> {
        let clip = self.record_cancellable(name, inputs, magics, Some(cancel))?;
        serde_json::to_vec(&clip).map_err(|error| PreviewFailure::Failed(error.to_string()))
    }
}

/// Why `recording(name, revision)` has nothing to return. Java throws `ResponseStatusException`
/// with these statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RecordingError {
    /// 503
    #[error("Previews are being generated")]
    Generating,
    /// 409
    #[error("Preview revision changed")]
    RevisionChanged,
    /// 404
    #[error("Preview unavailable")]
    Unavailable,
}

struct Published {
    catalog: PreviewCatalog,
    recordings: HashMap<String, Arc<Vec<u8>>>,
}

impl Published {
    fn status_only(status: &str) -> Arc<Published> {
        Arc::new(Published {
            catalog: PreviewCatalog {
                status: Some(status.to_string()),
                revision: None,
                magics: Some(Vec::new()),
            },
            recordings: HashMap::new(),
        })
    }
}

#[derive(Default)]
struct WorkerState {
    generation: u64,
    running: bool,
    closed: bool,
}

struct Shared {
    inputs: Arc<dyn PreviewInputSource>,
    parser: Arc<dyn PreviewMagicSource>,
    recorder: Arc<dyn PreviewClipRecorder>,
    limits: PreviewProperties,
    state: Mutex<WorkerState>,
    published: RwLock<Arc<Published>>,
    // shutdownNow(): interrupts the capture in progress
    cancel: AtomicBool,
}

impl Shared {
    fn lock_state(&self) -> MutexGuard<'_, WorkerState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn publish(&self, published: Arc<Published>) {
        *self
            .published
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = published;
    }

    fn snapshot(&self) -> Arc<Published> {
        self.published
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[derive(Clone)]
pub struct MagicPreviewService {
    shared: Arc<Shared>,
}

/// A generation ended without publishing: the service closed or was cancelled mid-capture.
struct Abandoned;

impl MagicPreviewService {
    pub fn new(
        inputs: Arc<dyn PreviewInputSource>,
        parser: Arc<dyn PreviewMagicSource>,
        recorder: Arc<dyn PreviewClipRecorder>,
        limits: PreviewProperties,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                inputs,
                parser,
                recorder,
                limits,
                state: Mutex::new(WorkerState::default()),
                published: RwLock::new(Published::status_only("generating")),
                cancel: AtomicBool::new(false),
            }),
        }
    }

    /// `@EventListener(ApplicationReadyEvent)`: the first generation.
    pub fn warm_up(&self) {
        self.invalidate();
    }

    /// Coalesces invalidations; at most one catalog is being simulated at a time.
    pub fn invalidate(&self) {
        let mut state = self.shared.lock_state();
        if state.closed {
            return;
        }
        state.generation += 1;
        self.shared.publish(Published::status_only("generating"));
        if !state.running {
            state.running = true;
            let shared = self.shared.clone();
            let spawned = std::thread::Builder::new()
                .name("magic-preview".to_string())
                .spawn(move || generate(&shared));
            if let Err(spawn_error) = spawned {
                error!("[Preview] Catalog generation failed: {spawn_error}");
                state.running = false;
                self.shared.publish(Published::status_only("failed"));
            }
        }
    }

    pub fn catalog(&self) -> PreviewCatalog {
        self.shared.snapshot().catalog.clone()
    }

    /// The recording of `name` in catalog `revision`, as a copy.
    pub fn recording(&self, name: &str, revision: &str) -> Result<Vec<u8>, RecordingError> {
        let snapshot = self.shared.snapshot();
        if snapshot.catalog.status.as_deref() != Some("ready") {
            return Err(RecordingError::Generating);
        }
        if snapshot.catalog.revision.as_deref() != Some(revision) {
            return Err(RecordingError::RevisionChanged);
        }
        snapshot
            .recordings
            .get(name)
            .map(|bytes| bytes.as_ref().clone())
            .ok_or(RecordingError::Unavailable)
    }

    /// `@PreDestroy`: no new generation, and the one in progress stops at its next tick.
    pub fn close(&self) {
        let mut state = self.shared.lock_state();
        state.closed = true;
        self.shared.cancel.store(true, Ordering::Relaxed);
    }
}

impl CacheInvalidation for MagicPreviewService {
    fn invalidate_cache(&self) {
        self.invalidate();
    }
}

fn generate(shared: &Shared) {
    loop {
        if shared.cancel.load(Ordering::Relaxed) {
            return;
        }
        let requested = shared.lock_state().generation;
        let result = match catch_unwind(AssertUnwindSafe(|| generate_catalog(shared, requested))) {
            Ok(Ok(Ok(published))) => Arc::new(published),
            Ok(Ok(Err(Abandoned))) => return,
            Ok(Err(failure)) => {
                error!("[Preview] Catalog generation failed: {failure:#}");
                Published::status_only("failed")
            }
            Err(payload) => {
                error!(
                    "[Preview] Catalog generation failed: {}",
                    panic_message(payload.as_ref())
                );
                Published::status_only("failed")
            }
        };
        let mut state = shared.lock_state();
        if state.closed {
            return;
        }
        if requested != state.generation {
            continue;
        }
        shared.publish(result);
        state.running = false;
        return;
    }
}

fn generate_catalog(
    shared: &Shared,
    requested: u64,
) -> anyhow::Result<Result<Published, Abandoned>> {
    let inputs = shared.inputs.snapshot()?;
    let magics: BTreeMap<String, Arc<BoundMagic>> = shared
        .parser
        .get_all_magics()
        .into_iter()
        .map(|magic| (magic.name.clone(), magic))
        .collect();
    let mut entries = Vec::new();
    let mut recordings = HashMap::new();
    for name in magics.keys() {
        {
            let state = shared.lock_state();
            if requested != state.generation || state.closed {
                break;
            }
        }
        let recorded = shared
            .recorder
            .record(name, &inputs, &magics, &shared.cancel)
            .and_then(|bytes| {
                if bytes.len() as i64 > shared.limits.max_clip_bytes as i64 {
                    Err(PreviewFailure::Failed(
                        "Preview byte limit exceeded".to_string(),
                    ))
                } else {
                    Ok(bytes)
                }
            });
        match recorded {
            Ok(bytes) => {
                entries.push(Entry {
                    name: Some(name.clone()),
                    hash: Some(hash(&bytes)),
                    bytes: bytes.len() as i32,
                    available: true,
                });
                recordings.insert(name.clone(), Arc::new(bytes));
            }
            Err(PreviewFailure::Cancelled) => return Ok(Err(Abandoned)),
            Err(PreviewFailure::Failed(message)) => {
                // Only the magic name is public; exception details remain in server diagnostics.
                warn!("[Preview] {name} unavailable: {message}");
                entries.push(Entry {
                    name: Some(name.clone()),
                    hash: None,
                    bytes: 0,
                    available: false,
                });
            }
        }
    }
    let revision = hash(&serde_json::to_vec(&entries)?);
    Ok(Ok(Published {
        catalog: PreviewCatalog {
            status: Some("ready".to_string()),
            revision: Some(revision),
            magics: Some(entries),
        },
        recordings,
    }))
}

/// Lower-case hex SHA-256.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    //! `MagicPreviewServiceTest`.

    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use ac_sim::game::domain::magic::element_type::ElementType;
    use ac_sim::game::domain::magic::magic_registry::MagicRegistry;

    use super::*;

    struct Inputs(Mutex<Vec<BTreeMap<String, f64>>>);

    impl PreviewInputSource for Inputs {
        fn snapshot(&self) -> anyhow::Result<BTreeMap<String, f64>> {
            let mut values = self.0.lock().unwrap();
            // thenReturn(a, b): later calls repeat the last value
            Ok(if values.len() > 1 {
                values.remove(0)
            } else {
                values[0].clone()
            })
        }
    }

    struct Magics(Vec<&'static str>);

    impl PreviewMagicSource for Magics {
        fn get_all_magics(&self) -> Vec<Arc<BoundMagic>> {
            let fire_shot = MagicRegistry::standard()
                .get_bean("fire_shot")
                .expect("fire_shot is registered");
            self.0
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    Arc::new(BoundMagic::new(
                        index as i64 + 1,
                        *name,
                        ElementType::Fire,
                        fire_shot.clone(),
                    ))
                })
                .collect()
        }
    }

    fn limits() -> PreviewProperties {
        PreviewProperties {
            max_objects: 512,
            max_ticks: 600,
            max_clip_bytes: 4 * 1024 * 1024,
        }
    }

    fn await_ready(service: &MagicPreviewService) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while service.catalog().status.as_deref() != Some("ready") {
            assert!(Instant::now() < deadline, "the catalog never became ready");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    struct BlockingRecorder {
        calls: AtomicUsize,
        entered: Mutex<Option<mpsc::Sender<()>>>,
        proceed: Mutex<Option<mpsc::Receiver<()>>>,
    }

    impl PreviewClipRecorder for BlockingRecorder {
        fn record(
            &self,
            _name: &str,
            inputs: &BTreeMap<String, f64>,
            _magics: &BTreeMap<String, Arc<BoundMagic>>,
            _cancel: &AtomicBool,
        ) -> Result<Vec<u8>, PreviewFailure> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                if let Some(entered) = self.entered.lock().unwrap().take() {
                    entered.send(()).unwrap();
                }
                if let Some(proceed) = self.proceed.lock().unwrap().take() {
                    let _ = proceed.recv_timeout(Duration::from_secs(3));
                }
            }
            Ok(
                serde_json::to_vec(&serde_json::json!({ "damage": inputs["fire_shot.damage"] }))
                    .unwrap(),
            )
        }
    }

    #[test]
    fn invalidation_discards_in_flight_catalog_and_publishes_only_current_generation() {
        let (entered_sender, entered) = mpsc::channel();
        let (proceed, proceed_receiver) = mpsc::channel();
        let recorder = Arc::new(BlockingRecorder {
            calls: AtomicUsize::new(0),
            entered: Mutex::new(Some(entered_sender)),
            proceed: Mutex::new(Some(proceed_receiver)),
        });
        let service = MagicPreviewService::new(
            Arc::new(Inputs(Mutex::new(vec![
                BTreeMap::from([("fire_shot.damage".to_string(), 100.0)]),
                BTreeMap::from([("fire_shot.damage".to_string(), 200.0)]),
            ]))),
            Arc::new(Magics(vec!["fire_shot"])),
            recorder.clone(),
            limits(),
        );
        service.invalidate();
        entered.recv_timeout(Duration::from_secs(3)).unwrap();
        service.invalidate();
        assert_eq!(service.catalog().status.as_deref(), Some("generating"));
        proceed.send(()).unwrap();
        await_ready(&service);
        let revision = service.catalog().revision.unwrap();
        let recording: serde_json::Value =
            serde_json::from_slice(&service.recording("fire_shot", &revision).unwrap()).unwrap();
        assert_eq!(recording["damage"].as_f64(), Some(200.0));
        assert_eq!(recorder.calls.load(Ordering::SeqCst), 2);
        for _ in 0..10 {
            service.catalog();
        }
        assert_eq!(recorder.calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            service.recording("fire_shot", "old"),
            Err(RecordingError::RevisionChanged)
        );
        service.close();
    }

    struct PartialRecorder;

    impl PreviewClipRecorder for PartialRecorder {
        fn record(
            &self,
            name: &str,
            _inputs: &BTreeMap<String, f64>,
            _magics: &BTreeMap<String, Arc<BoundMagic>>,
            _cancel: &AtomicBool,
        ) -> Result<Vec<u8>, PreviewFailure> {
            if name == "fire_shot" {
                Ok(br#"{"version":2}"#.to_vec())
            } else {
                Err(PreviewFailure::Failed("No scenario".to_string()))
            }
        }
    }

    #[test]
    fn one_unavailable_magic_does_not_discard_successful_recordings() {
        let service = MagicPreviewService::new(
            Arc::new(Inputs(Mutex::new(vec![BTreeMap::new()]))),
            Arc::new(Magics(vec!["fire_shot", "new_magic"])),
            Arc::new(PartialRecorder),
            limits(),
        );
        assert_eq!(service.catalog().status.as_deref(), Some("generating"));
        assert_eq!(
            service.recording("fire_shot", "any"),
            Err(RecordingError::Generating)
        );
        service.invalidate();
        await_ready(&service);
        let catalog = service.catalog();
        let available: Vec<bool> = catalog
            .magics
            .unwrap()
            .iter()
            .map(|entry| entry.available)
            .collect();
        assert_eq!(available, [true, false]);
        let revision = catalog.revision.unwrap();
        let mut bytes = service.recording("fire_shot", &revision).unwrap();
        bytes[0] = 0;
        assert_eq!(service.recording("fire_shot", &revision).unwrap()[0], b'{');
        assert_eq!(
            service.recording("new_magic", &revision),
            Err(RecordingError::Unavailable)
        );
        service.close();
    }

    #[test]
    fn hashes_as_lower_case_hex_sha256() {
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
