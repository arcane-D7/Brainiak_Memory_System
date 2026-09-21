use crate::{
    CachedHashes, IndexDelta, IndexOptions, IndexOutput, Result, build_index_with_options,
    save_index_delta, update_index_for_file, validate_embeddings_for_manifest,
};
use brainiak_memory::{VectorIndex, ann_generations::AnnGenerationStore};
use brainiak_models::VectorSpaceManifest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, RwLock, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub type GraphUpdateHook =
    Arc<dyn Fn(Arc<ManagedIndexSnapshot>) -> std::result::Result<(), String> + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexFreshness {
    Fresh,
    Pending,
    Stale,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexManagerStatus {
    pub workspace_id: String,
    pub revision: u64,
    pub freshness: IndexFreshness,
    pub pending_files: usize,
    pub last_success_unix_ms: Option<u128>,
    pub stale_reason: Option<String>,
    pub ann_generation: Option<u64>,
    pub ann_pending: bool,
    pub ann_ready: bool,
    pub graph_pending: bool,
    pub graph_ready: bool,
    pub graph_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedIndexSnapshot {
    pub workspace_id: String,
    pub revision: u64,
    pub index: Arc<IndexOutput>,
    pub manifest: Option<VectorSpaceManifest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationStatus {
    Started,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexMigrationJob {
    pub workspace_id: String,
    pub migration_id: u64,
    pub from_generation: Option<u64>,
    pub to_generation: u64,
    pub from_manifest: Option<VectorSpaceManifest>,
    pub to_manifest: VectorSpaceManifest,
    pub rollback_generation: Option<u64>,
    pub status: MigrationStatus,
    pub started_at_unix_ms: u128,
    pub completed_at_unix_ms: Option<u128>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone)]
struct ManagerState {
    snapshot: Arc<ManagedIndexSnapshot>,
    status: IndexManagerStatus,
    cache: CachedHashes,
    pending: VecDeque<PathBuf>,
}

pub struct IndexManager {
    roots: Vec<String>,
    persistence_path: Option<PathBuf>,
    state: Arc<RwLock<ManagerState>>,
    watchers: std::sync::Mutex<Vec<crate::WatchGuard>>,
    ann_store: Option<AnnGenerationStore>,
    ann_sender: Option<mpsc::Sender<Arc<ManagedIndexSnapshot>>>,
    migration_path: Option<PathBuf>,
    invalidation_hook: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    graph_update_hook: RwLock<Option<GraphUpdateHook>>,
    /// Signals the background reconcile worker that new changes are pending.
    reconcile_sender: RwLock<Option<mpsc::Sender<()>>>,
}

impl IndexManager {
    pub fn open(
        workspace_id: impl Into<String>,
        roots: Vec<String>,
        persistence_path: Option<PathBuf>,
        manifest: Option<VectorSpaceManifest>,
    ) -> Result<Self> {
        let workspace_id = workspace_id.into();
        if workspace_id.trim().is_empty() || roots.is_empty() {
            return Err(crate::IndexerError::NotFound(
                "workspace ID and roots are required".to_string(),
            ));
        }
        let cache_path = persistence_path
            .as_ref()
            .map(|path| path.with_file_name("file_hashes.json"));
        let persisted = persistence_path.as_ref().and_then(|path| {
            std::fs::read(path)
                .ok()
                .and_then(|bytes| bincode::deserialize::<ManagedIndexSnapshot>(&bytes).ok())
                .filter(|snapshot| snapshot.workspace_id == workspace_id)
        });
        let (mut index, revision, persisted_manifest) = if let Some(snapshot) = persisted {
            (snapshot.index, snapshot.revision, snapshot.manifest)
        } else if let Some(path) = persistence_path.as_ref() {
            (
                Arc::new(
                    crate::load_index_with_delta(path).unwrap_or(build_index_with_options(
                        &roots,
                        &IndexOptions {
                            cache_path: cache_path.clone(),
                            ..Default::default()
                        },
                    )?),
                ),
                1,
                None,
            )
        } else {
            (
                Arc::new(build_index_with_options(&roots, &IndexOptions::default())?),
                1,
                None,
            )
        };
        let active_manifest = persisted_manifest
            .or(manifest)
            .or_else(|| index.vector_manifest.clone());
        if let Some(active_manifest) = &active_manifest {
            Arc::make_mut(&mut index).vector_manifest = Some(active_manifest.clone());
        }
        let ann_store = persistence_path
            .as_ref()
            .map(|path| AnnGenerationStore::open(path.with_file_name("ann-generations")));
        let ann_store = match ann_store {
            Some(Ok(store)) => Some(store),
            Some(Err(error)) => return Err(crate::IndexerError::NotFound(error.to_string())),
            None => None,
        };
        let mut active_manifest = active_manifest;
        if let Some(manifest) = &mut active_manifest {
            manifest.index_generation = revision;
            Arc::make_mut(&mut index).vector_manifest = Some(manifest.clone());
        }
        let status = IndexManagerStatus {
            workspace_id: workspace_id.clone(),
            revision,
            freshness: IndexFreshness::Fresh,
            pending_files: 0,
            last_success_unix_ms: Some(now_unix_ms()),
            stale_reason: None,
            ann_generation: None,
            ann_pending: false,
            ann_ready: false,
            graph_pending: false,
            graph_ready: false,
            graph_error: None,
        };
        let snapshot = ManagedIndexSnapshot {
            workspace_id,
            revision,
            index,
            manifest: active_manifest,
        };
        let mut manager = Self {
            roots,
            persistence_path: persistence_path.clone(),
            state: Arc::new(RwLock::new(ManagerState {
                snapshot: Arc::new(snapshot),
                status,
                cache: cache_path
                    .as_ref()
                    .map(crate::load_hash_cache)
                    .unwrap_or_default(),
                pending: VecDeque::new(),
            })),
            watchers: std::sync::Mutex::new(Vec::new()),
            ann_sender: None,
            migration_path: persistence_path
                .as_ref()
                .map(|path| path.with_file_name("index-migration.json")),
            ann_store,
            invalidation_hook: RwLock::new(None),
            graph_update_hook: RwLock::new(None),
            reconcile_sender: RwLock::new(None),
        };
        if let Some(store) = manager.ann_store.clone() {
            manager.ann_sender = Some(start_ann_worker(manager.state.clone(), store));
        }
        manager.persist_snapshot(&manager.snapshot())?;
        let snapshot = manager.snapshot();
        if let Some(generation) = manager.load_compatible_ann_generation(&snapshot)? {
            let mut state = manager.state.write().expect("index manager lock poisoned");
            state.status.ann_generation = Some(generation);
            state.status.ann_pending = false;
            state.status.ann_ready = true;
        } else {
            manager.schedule_ann_generation(snapshot);
        }
        Ok(manager)
    }

    pub fn start_watching(self: &Arc<Self>) -> Result<()> {
        let mut watchers = self
            .watchers
            .lock()
            .map_err(|_| crate::IndexerError::NotFound("watcher lock poisoned".to_string()))?;
        if !watchers.is_empty() {
            return Ok(());
        }
        let weak = Arc::downgrade(self);
        for root in &self.roots {
            let weak = weak.clone();
            watchers.push(crate::start_watching(root, move |event| {
                if let Some(manager) = weak.upgrade() {
                    let _ = manager.queue_change(event.path);
                }
            })?);
        }
        // Start the background reconcile worker so queued changes are applied
        // incrementally (per-file) without a full rebuild.
        self.start_reconcile_worker();
        Ok(())
    }

    /// Spawn a background worker that drains `pending` and applies each change
    /// via `reconcile_pending` (per-file incremental update). Debounced so a
    /// burst of filesystem events coalesces into a single reconcile pass.
    fn start_reconcile_worker(self: &Arc<Self>) {
        let (tx, rx) = mpsc::channel::<()>();
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || {
            // Debounce: wait for a quiet window before reconciling.
            while rx.recv().is_ok() {
                // Drain any further signals that arrived during the quiet window.
                while rx.try_recv().is_ok() {}
                std::thread::sleep(Duration::from_millis(400));
                if let Some(manager) = weak.upgrade() {
                    let _ = manager.reconcile_pending();
                }
            }
        });
        if let Ok(mut sender) = self.reconcile_sender.write() {
            *sender = Some(tx);
        }
    }

    /// Install a callback for consumers that maintain derived search caches.
    /// The callback is invoked after a new authoritative revision is published.
    pub fn set_invalidation_hook(&self, hook: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut current) = self.invalidation_hook.write() {
            *current = Some(hook);
        }
    }

    /// Install the graph persistence operation owned by this manager.
    ///
    /// The manager controls when graph work starts and reports its completion;
    /// the hook only supplies the storage-specific graph rebuild operation.
    pub fn set_graph_update_hook(&self, hook: GraphUpdateHook) {
        if let Ok(mut current) = self.graph_update_hook.write() {
            *current = Some(hook);
        }
    }

    fn notify_invalidation(&self) {
        if let Ok(hook) = self.invalidation_hook.read()
            && let Some(hook) = hook.as_ref()
        {
            hook();
        }
    }

    fn schedule_graph_update(&self, snapshot: Arc<ManagedIndexSnapshot>) {
        let hook = self
            .graph_update_hook
            .read()
            .ok()
            .and_then(|current| current.clone());
        let Some(hook) = hook else {
            return;
        };
        let revision = snapshot.revision;
        if let Ok(mut state) = self.state.write()
            && state.snapshot.revision == revision
        {
            state.status.graph_pending = true;
            state.status.graph_ready = false;
            state.status.graph_error = None;
        }
        let state = self.state.clone();
        let spawn = std::thread::Builder::new()
            .name("brainiak-graph-update".to_string())
            .spawn(move || {
                let result = hook(snapshot);
                let Ok(mut state) = state.write() else {
                    return;
                };
                if state.snapshot.revision != revision {
                    return;
                }
                state.status.graph_pending = false;
                state.status.graph_ready = result.is_ok();
                state.status.graph_error = result.err();
            });
        if spawn.is_err()
            && let Ok(mut state) = self.state.write()
            && state.snapshot.revision == revision
        {
            state.status.graph_pending = false;
            state.status.graph_ready = false;
            state.status.graph_error = Some("failed to start graph update worker".to_string());
        }
    }

    pub fn snapshot(&self) -> Arc<ManagedIndexSnapshot> {
        self.state
            .read()
            .expect("index manager lock poisoned")
            .snapshot
            .clone()
    }

    pub fn status(&self) -> IndexManagerStatus {
        self.state
            .read()
            .expect("index manager lock poisoned")
            .status
            .clone()
    }

    pub fn migration_job(&self) -> Result<Option<IndexMigrationJob>> {
        let Some(path) = self.migration_path.as_ref() else {
            return Ok(None);
        };
        let Ok(bytes) = std::fs::read(path) else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes).map(Some).map_err(Into::into)
    }

    pub fn queue_change(&self, path: impl Into<PathBuf>) -> Result<()> {
        {
            let mut state = self.state.write().expect("index manager lock poisoned");
            let path = path.into();
            if !state.pending.contains(&path) {
                state.pending.push_back(path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Pending;
            state.status.stale_reason = Some("filesystem changes await reconciliation".to_string());
            state.status.ann_generation = None;
            state.status.ann_pending = false;
            state.status.ann_ready = false;
            state.status.graph_pending = false;
            state.status.graph_ready = false;
            state.status.graph_error = None;
        }
        self.notify_invalidation();
        // Wake the background reconcile worker so the change is applied
        // incrementally (per-file) rather than waiting for a full rebuild.
        if let Ok(sender) = self.reconcile_sender.read()
            && let Some(sender) = sender.as_ref()
        {
            let _ = sender.send(());
        }
        Ok(())
    }

    pub fn reconcile_pending(&self) -> Result<IndexManagerStatus> {
        let (pending, previous_index, mut snapshot, mut cache) = {
            let mut state = self.state.write().expect("index manager lock poisoned");
            (
                state.pending.drain(..).collect::<Vec<_>>(),
                state.snapshot.index.clone(),
                (*state.snapshot).clone(),
                state.cache.clone(),
            )
        };
        if pending.is_empty() {
            return Ok(self.status());
        }
        for path in &pending {
            if let Err(error) = update_index_for_file(
                Arc::make_mut(&mut snapshot.index),
                &mut cache,
                &path.to_string_lossy(),
            ) {
                let mut state = self.state.write().expect("index manager lock poisoned");
                for pending_path in pending.into_iter().rev() {
                    state.pending.push_front(pending_path);
                }
                state.status.pending_files = state.pending.len();
                state.status.freshness = IndexFreshness::Failed;
                state.status.stale_reason = Some(error.to_string());
                return Err(error);
            }
        }
        snapshot.revision = snapshot.revision.saturating_add(1);
        if let Some(manifest) = snapshot.manifest.as_mut() {
            manifest.index_generation = snapshot.revision;
            Arc::make_mut(&mut snapshot.index).vector_manifest = Some(manifest.clone());
        }
        if let Err(error) = self.persist_snapshot(&snapshot) {
            let mut state = self.state.write().expect("index manager lock poisoned");
            for pending_path in pending.into_iter().rev() {
                state.pending.push_front(pending_path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Failed;
            state.status.stale_reason = Some(error.to_string());
            state.status.ann_ready = false;
            return Err(error);
        }
        if let Err(error) = self.persist_delta(&previous_index, &snapshot.index, &pending) {
            let mut state = self.state.write().expect("index manager lock poisoned");
            for pending_path in pending.into_iter().rev() {
                state.pending.push_front(pending_path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Failed;
            state.status.stale_reason = Some(error.to_string());
            state.status.ann_ready = false;
            return Err(error);
        }
        let mut state = self.state.write().expect("index manager lock poisoned");
        state.cache = cache;
        state.snapshot = Arc::new(snapshot);
        state.status.revision = state.snapshot.revision;
        state.status.pending_files = 0;
        state.status.freshness = IndexFreshness::Fresh;
        state.status.last_success_unix_ms = Some(now_unix_ms());
        state.status.stale_reason = None;
        let snapshot = state.snapshot.clone();
        drop(state);
        self.schedule_ann_generation(snapshot.clone());
        self.notify_invalidation();
        self.schedule_graph_update(snapshot);
        Ok(self.status())
    }

    /// Reconcile pending filesystem changes and regenerate dense vectors for
    /// the changed files and symbols through the active embedding role.
    pub async fn reconcile_pending_with_embedding_engine(
        &self,
        engine: &brainiak_models::EmbeddingEngine,
        batch_size: usize,
    ) -> Result<IndexManagerStatus> {
        if batch_size == 0 {
            return Err(crate::IndexerError::NotFound(
                "embedding batch size must be greater than zero".to_string(),
            ));
        }
        let (pending, previous_index, mut snapshot, mut cache) = {
            let mut state = self.state.write().expect("index manager lock poisoned");
            (
                state.pending.drain(..).collect::<Vec<_>>(),
                state.snapshot.index.clone(),
                (*state.snapshot).clone(),
                state.cache.clone(),
            )
        };
        if pending.is_empty() {
            return Ok(self.status());
        }

        let mut failed_paths: Vec<PathBuf> = Vec::new();
        let mut last_error: Option<crate::IndexerError> = None;
        for path in &pending {
            if let Err(error) = update_index_for_file(
                Arc::make_mut(&mut snapshot.index),
                &mut cache,
                &path.to_string_lossy(),
            ) {
                // Resilience (S91 gap15): a single unreadable/corrupt file
                // must not block the whole pending queue. Skip it, remember
                // the failure for the stale reason, and keep reconciling.
                failed_paths.push(path.clone());
                last_error = Some(error);
            }
        }
        if failed_paths.len() == pending.len() {
            // Everything failed: re-queue and surface Failed as before.
            let error = last_error.unwrap_or_else(|| {
                crate::IndexerError::NotFound("all pending files failed to reconcile".to_string())
            });
            let mut state = self.state.write().expect("index manager lock poisoned");
            for pending_path in pending.into_iter().rev() {
                state.pending.push_front(pending_path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Failed;
            state.status.stale_reason = Some(error.to_string());
            state.status.ann_ready = false;
            return Err(error);
        }

        let Some(manifest) = snapshot.manifest.as_ref() else {
            let error = crate::IndexerError::NotFound(
                "cannot regenerate embeddings without an active vector manifest".to_string(),
            );
            let mut state = self.state.write().expect("index manager lock poisoned");
            for pending_path in pending.into_iter().rev() {
                state.pending.push_front(pending_path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Failed;
            state.status.stale_reason = Some(error.to_string());
            state.status.ann_ready = false;
            return Err(error);
        };
        let mut changed_output = IndexOutput {
            file_infos: snapshot
                .index
                .file_infos
                .iter()
                .filter(|file| {
                    pending
                        .iter()
                        .any(|path| path.to_string_lossy() == file.path)
                })
                .cloned()
                .collect(),
            symbols: snapshot
                .index
                .symbols
                .iter()
                .filter(|symbol| {
                    pending
                        .iter()
                        .any(|path| path.to_string_lossy() == symbol.file)
                })
                .cloned()
                .collect(),
            ..Default::default()
        };
        if !changed_output.file_infos.is_empty() || !changed_output.symbols.is_empty() {
            if let Err(error) =
                crate::compute_embeddings_with_engine(&mut changed_output, engine, batch_size).await
            {
                let error = crate::IndexerError::NotFound(error.to_string());
                let mut state = self.state.write().expect("index manager lock poisoned");
                for pending_path in pending.into_iter().rev() {
                    state.pending.push_front(pending_path);
                }
                state.status.pending_files = state.pending.len();
                state.status.freshness = IndexFreshness::Failed;
                state.status.stale_reason = Some(error.to_string());
                state.status.ann_ready = false;
                return Err(error);
            }
            let Some(generated_manifest) = changed_output.vector_manifest.as_ref() else {
                let error = crate::IndexerError::NotFound(
                    "embedding engine produced no vector manifest".to_string(),
                );
                let mut state = self.state.write().expect("index manager lock poisoned");
                for pending_path in pending.into_iter().rev() {
                    state.pending.push_front(pending_path);
                }
                state.status.pending_files = state.pending.len();
                state.status.freshness = IndexFreshness::Failed;
                state.status.stale_reason = Some(error.to_string());
                state.status.ann_ready = false;
                return Err(error);
            };
            if generated_manifest.provider_id != manifest.provider_id
                || generated_manifest.provider_kind != manifest.provider_kind
                || generated_manifest.model_id != manifest.model_id
                || generated_manifest.model_revision != manifest.model_revision
                || generated_manifest.vector_space_id != manifest.vector_space_id
                || generated_manifest.dimension != manifest.dimension
            {
                let error = crate::IndexerError::NotFound(
                    "embedding engine produced a vector space incompatible with the active manifest"
                        .to_string(),
                );
                let mut state = self.state.write().expect("index manager lock poisoned");
                for pending_path in pending.into_iter().rev() {
                    state.pending.push_front(pending_path);
                }
                state.status.pending_files = state.pending.len();
                state.status.freshness = IndexFreshness::Failed;
                state.status.stale_reason = Some(error.to_string());
                state.status.ann_ready = false;
                return Err(error);
            }
        }

        {
            let index = Arc::make_mut(&mut snapshot.index);
            for (path, embedding) in changed_output.file_embeddings {
                index.file_embeddings.insert(path, embedding);
            }
            for (key, embedding) in changed_output.symbol_embeddings {
                index.symbol_embeddings.insert(key, embedding);
            }
        }
        snapshot.revision = snapshot.revision.saturating_add(1);
        if let Some(manifest) = snapshot.manifest.as_mut() {
            manifest.index_generation = snapshot.revision;
            Arc::make_mut(&mut snapshot.index).vector_manifest = Some(manifest.clone());
        }
        if let Err(error) = self.persist_snapshot(&snapshot) {
            let mut state = self.state.write().expect("index manager lock poisoned");
            for pending_path in pending.into_iter().rev() {
                state.pending.push_front(pending_path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Failed;
            state.status.stale_reason = Some(error.to_string());
            state.status.ann_ready = false;
            return Err(error);
        }
        if let Err(error) = self.persist_delta(&previous_index, &snapshot.index, &pending) {
            let mut state = self.state.write().expect("index manager lock poisoned");
            for pending_path in pending.into_iter().rev() {
                state.pending.push_front(pending_path);
            }
            state.status.pending_files = state.pending.len();
            state.status.freshness = IndexFreshness::Failed;
            state.status.stale_reason = Some(error.to_string());
            state.status.ann_ready = false;
            return Err(error);
        }
        let mut state = self.state.write().expect("index manager lock poisoned");
        state.cache = cache;
        state.snapshot = Arc::new(snapshot);
        state.status.revision = state.snapshot.revision;
        state.status.pending_files = 0;
        state.status.freshness = IndexFreshness::Fresh;
        state.status.last_success_unix_ms = Some(now_unix_ms());
        state.status.stale_reason = None;
        let snapshot = state.snapshot.clone();
        drop(state);
        self.schedule_ann_generation(snapshot.clone());
        self.notify_invalidation();
        self.schedule_graph_update(snapshot);
        Ok(self.status())
    }

    pub fn reconcile_all(&self) -> Result<IndexManagerStatus> {
        self.reconcile_all_with_mode(false)
    }

    pub fn reconcile_all_with_mode(&self, full: bool) -> Result<IndexManagerStatus> {
        let cache_path = self
            .persistence_path
            .as_ref()
            .filter(|_| !full)
            .map(|path| path.with_file_name("file_hashes.json"));
        let index = build_index_with_options(
            &self.roots,
            &IndexOptions {
                cache_path: cache_path.clone(),
                ..Default::default()
            },
        )?;
        let mut snapshot = (*self.snapshot()).clone();
        snapshot.index = Arc::new(index);
        snapshot.revision = snapshot.revision.saturating_add(1);
        if let Some(manifest) = snapshot.manifest.as_mut() {
            manifest.index_generation = snapshot.revision;
            Arc::make_mut(&mut snapshot.index).vector_manifest = Some(manifest.clone());
        }
        self.persist_snapshot(&snapshot)?;
        self.clear_delta()?;
        let mut state = self.state.write().expect("index manager lock poisoned");
        state.snapshot = Arc::new(snapshot);
        state.cache = cache_path
            .as_ref()
            .map(crate::load_hash_cache)
            .unwrap_or_default();
        state.pending.clear();
        state.status.revision = state.snapshot.revision;
        state.status.pending_files = 0;
        state.status.freshness = IndexFreshness::Fresh;
        state.status.last_success_unix_ms = Some(now_unix_ms());
        state.status.stale_reason = None;
        let snapshot = state.snapshot.clone();
        drop(state);
        self.schedule_ann_generation(snapshot.clone());
        self.notify_invalidation();
        self.schedule_graph_update(snapshot);
        Ok(self.status())
    }

    /// Rebuild the authoritative index and generate all dense vectors through
    /// the selected embedding role. No implicit provider or model selection is
    /// performed here; the caller supplies the already-configured engine.
    pub async fn rebuild_with_embedding_engine(
        &self,
        engine: &brainiak_models::EmbeddingEngine,
        project_id: Option<String>,
        batch_size: usize,
        full: bool,
    ) -> Result<IndexManagerStatus> {
        let cache_path = self
            .persistence_path
            .as_ref()
            .filter(|_| !full)
            .map(|path| path.with_file_name("file_hashes.json"));
        let mut index = build_index_with_options(
            &self.roots,
            &IndexOptions {
                cache_path: cache_path.clone(),
                ..Default::default()
            },
        )?;
        crate::compute_embeddings_with_engine(&mut index, engine, batch_size)
            .await
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?;
        let previous_snapshot = self.snapshot();
        let next_revision = previous_snapshot.revision.saturating_add(1);
        let mut manifest = index.vector_manifest.take().ok_or_else(|| {
            crate::IndexerError::NotFound(
                "embedding engine produced no vector manifest".to_string(),
            )
        })?;
        manifest.workspace_id = previous_snapshot.workspace_id.clone();
        manifest.project_id = project_id;
        manifest.index_generation = next_revision;
        manifest.validate().map_err(|error| {
            crate::IndexerError::NotFound(format!("invalid embedding manifest: {error}"))
        })?;
        index.vector_manifest = Some(manifest.clone());
        let snapshot = ManagedIndexSnapshot {
            workspace_id: previous_snapshot.workspace_id.clone(),
            revision: next_revision,
            index: Arc::new(index),
            manifest: Some(manifest.clone()),
        };
        let migration = if previous_snapshot
            .manifest
            .as_ref()
            .is_some_and(|previous| !previous.is_compatible_with(&manifest))
        {
            let job = IndexMigrationJob {
                workspace_id: snapshot.workspace_id.clone(),
                migration_id: next_revision,
                from_generation: previous_snapshot
                    .manifest
                    .as_ref()
                    .map(|m| m.index_generation),
                to_generation: next_revision,
                from_manifest: previous_snapshot.manifest.clone(),
                to_manifest: manifest.clone(),
                rollback_generation: previous_snapshot
                    .manifest
                    .as_ref()
                    .map(|m| m.index_generation),
                status: MigrationStatus::Started,
                started_at_unix_ms: now_unix_ms(),
                completed_at_unix_ms: None,
                failure_reason: None,
            };
            self.persist_migration(&job)?;
            Some(job)
        } else {
            None
        };
        if let Err(error) = self.persist_snapshot(&snapshot) {
            if let Some(mut job) = migration {
                job.status = MigrationStatus::Failed;
                job.failure_reason = Some(error.to_string());
                let _ = self.persist_migration(&job);
            }
            return Err(error);
        }
        if let Some(mut job) = migration {
            job.status = MigrationStatus::Completed;
            job.completed_at_unix_ms = Some(now_unix_ms());
            self.persist_migration(&job)?;
        }
        self.clear_delta()?;
        let mut state = self.state.write().expect("index manager lock poisoned");
        state.snapshot = Arc::new(snapshot);
        if let Some(cache_path) = cache_path {
            state.cache = crate::load_hash_cache(&cache_path);
        }
        state.pending.clear();
        state.status.revision = next_revision;
        state.status.pending_files = 0;
        state.status.freshness = IndexFreshness::Fresh;
        state.status.last_success_unix_ms = Some(now_unix_ms());
        state.status.stale_reason = None;
        let snapshot = state.snapshot.clone();
        drop(state);
        self.schedule_ann_generation(snapshot.clone());
        self.notify_invalidation();
        self.schedule_graph_update(snapshot);
        Ok(self.status())
    }

    fn schedule_ann_generation(&self, snapshot: Arc<ManagedIndexSnapshot>) {
        let Some(sender) = self.ann_sender.as_ref().cloned() else {
            return;
        };
        let has_dense_vectors = snapshot.index.file_embeddings.iter().next().is_some()
            || snapshot.index.symbol_embeddings.iter().next().is_some();
        if snapshot.manifest.is_none() || !has_dense_vectors {
            if let Ok(mut state) = self.state.write()
                && state.snapshot.revision == snapshot.revision
            {
                state.status.ann_generation = None;
                state.status.ann_pending = false;
                state.status.ann_ready = false;
            }
            return;
        }
        if let Ok(mut state) = self.state.write()
            && state.snapshot.revision == snapshot.revision
        {
            state.status.ann_generation = None;
            state.status.ann_pending = true;
            state.status.ann_ready = false;
        }
        let _ = sender.send(snapshot);
    }

    fn publish_ann_generation(
        store: &AnnGenerationStore,
        snapshot: &ManagedIndexSnapshot,
    ) -> Result<Option<u64>> {
        let Some(manifest) = snapshot.manifest.as_ref() else {
            return Ok(None);
        };
        if manifest.index_generation != snapshot.revision {
            return Err(crate::IndexerError::NotFound(
                "ANN manifest generation does not match index revision".to_string(),
            ));
        }
        let mut vector_index = VectorIndex::new();
        for (path, vector) in &snapshot.index.file_embeddings {
            vector_index.insert(format!("file:{path}"), vector.clone());
        }
        for (key, vector) in &snapshot.index.symbol_embeddings {
            vector_index.insert(format!("symbol:{key}"), vector.clone());
        }
        if vector_index.is_empty() {
            return Ok(None);
        }
        validate_embeddings_for_manifest(&snapshot.index, manifest)?;
        let new_ids = vector_index.ids();
        let tombstones = store
            .current()
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?
            .filter(|previous| {
                let mut previous_manifest = previous.manifest.clone();
                previous_manifest.index_generation = manifest.index_generation;
                previous_manifest.is_compatible_with(manifest)
            })
            .map(|previous| {
                previous
                    .vector_index
                    .ids()
                    .into_iter()
                    .filter(|id| !new_ids.contains(id))
                    .collect::<std::collections::HashSet<_>>()
            })
            .unwrap_or_default();
        let artifact = store
            .stage(
                snapshot.revision,
                manifest.clone(),
                vector_index,
                tombstones,
            )
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?;
        if !artifact.vector_index.is_ann_ready() {
            return Ok(None);
        }
        store
            .activate(snapshot.revision)
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?;
        Ok(Some(snapshot.revision))
    }

    /// Wait for the background ANN worker to finish the current generation.
    /// Query callers do not need this; they can use `ann_pending` and retain
    /// the exact/linear fallback while publication is in progress.
    pub fn wait_for_ann(&self, timeout: Duration) -> Result<bool> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let status = self.status();
            if !status.ann_pending {
                return Ok(status.ann_ready);
            }
            if std::time::Instant::now() >= deadline {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn load_compatible_ann_generation(
        &self,
        snapshot: &ManagedIndexSnapshot,
    ) -> Result<Option<u64>> {
        let Some(store) = &self.ann_store else {
            return Ok(None);
        };
        let Some(manifest) = snapshot.manifest.as_ref() else {
            return Ok(None);
        };
        let Some(current) = store
            .current()
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?
        else {
            return Ok(None);
        };
        if current.generation != snapshot.revision
            || !current.manifest.is_compatible_with(manifest)
            || !current.vector_index.is_ann_ready()
        {
            return Ok(None);
        }
        validate_embeddings_for_manifest(&snapshot.index, manifest)?;
        Ok(Some(current.generation))
    }

    /// Search the active persisted ANN generation without building a graph on
    /// the query path. Results are returned with stable `file:`/`symbol:` IDs.
    pub fn ann_search(&self, query: &[f32], k: usize) -> Result<Vec<(String, f32)>> {
        let Some(store) = &self.ann_store else {
            return Ok(Vec::new());
        };
        let snapshot = self.snapshot();
        let Some(manifest) = snapshot.manifest.as_ref() else {
            return Ok(Vec::new());
        };
        if manifest.index_generation != snapshot.revision || query.len() != manifest.dimension {
            return Ok(Vec::new());
        }
        let Some(current) = store
            .current()
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?
        else {
            return Ok(Vec::new());
        };
        if current.generation != snapshot.revision || !current.manifest.is_compatible_with(manifest)
        {
            return Ok(Vec::new());
        }
        store
            .search_current(query, k)
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))
    }

    pub fn compatible_manifest(&self, manifest: &VectorSpaceManifest) -> Result<()> {
        let snapshot = self.snapshot();
        let current = snapshot.manifest.as_ref().ok_or_else(|| {
            crate::IndexerError::NotFound("index has no vector-space manifest".to_string())
        })?;
        if current.is_compatible_with(manifest) {
            Ok(())
        } else {
            Err(crate::IndexerError::NotFound(
                "query manifest is incompatible with active index".to_string(),
            ))
        }
    }

    fn persist_snapshot(&self, snapshot: &ManagedIndexSnapshot) -> Result<()> {
        let Some(path) = self.persistence_path.as_ref() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension("index.tmp");
        let bytes = bincode::serialize(snapshot)
            .map_err(|error| crate::IndexerError::NotFound(error.to_string()))?;
        std::fs::write(&temp, bytes)?;
        std::fs::rename(temp, path)?;
        Ok(())
    }

    fn persist_delta(
        &self,
        previous: &IndexOutput,
        current: &IndexOutput,
        pending: &[PathBuf],
    ) -> Result<()> {
        let Some(path) = self.persistence_path.as_ref() else {
            return Ok(());
        };
        let pending_paths = pending
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<std::collections::HashSet<_>>();
        let changed_files = current
            .file_infos
            .iter()
            .filter(|file| pending_paths.contains(&file.path))
            .cloned()
            .collect();
        let removed_files = previous
            .file_infos
            .iter()
            .filter(|file| {
                pending_paths.contains(&file.path)
                    && !current
                        .file_infos
                        .iter()
                        .any(|current| current.path == file.path)
            })
            .map(|file| file.path.clone())
            .collect();
        let changed_symbols = current
            .symbols
            .iter()
            .filter(|symbol| pending_paths.contains(&symbol.file))
            .cloned()
            .collect();
        let changed_imports = current
            .import_graph
            .iter()
            .filter(|(path, _)| pending_paths.contains(*path))
            .map(|(path, imports)| (path.clone(), imports.clone()))
            .collect();
        let changed_file_embeddings = current
            .file_embeddings
            .iter()
            .filter(|(path, _)| pending_paths.contains(*path))
            .map(|(path, embedding)| (path.clone(), embedding.clone()))
            .collect();
        let changed_symbol_embeddings = current
            .symbol_embeddings
            .iter()
            .filter(|(key, _)| {
                key.split("::")
                    .next()
                    .is_some_and(|path| pending_paths.contains(path))
            })
            .map(|(key, embedding)| (key.clone(), embedding.clone()))
            .collect();
        save_index_delta(
            &IndexDelta {
                changed_files,
                removed_files,
                changed_symbols,
                changed_imports,
                changed_file_embeddings,
                changed_symbol_embeddings,
                timestamp: now_unix_ms() as u64,
            },
            path,
        )?;
        Ok(())
    }

    fn clear_delta(&self) -> Result<()> {
        let Some(path) = self.persistence_path.as_ref() else {
            return Ok(());
        };
        let delta_path = path.with_extension("delta.bin");
        match std::fs::remove_file(delta_path) {
            Ok(()) | Err(_) => Ok(()),
        }
    }

    fn persist_migration(&self, job: &IndexMigrationJob) -> Result<()> {
        let Some(path) = self.migration_path.as_ref() else {
            return Ok(());
        };
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_vec_pretty(job)?)?;
        std::fs::rename(temporary, path)?;
        Ok(())
    }
}

fn start_ann_worker(
    state: Arc<RwLock<ManagerState>>,
    store: AnnGenerationStore,
) -> mpsc::Sender<Arc<ManagedIndexSnapshot>> {
    let (sender, receiver) = mpsc::channel::<Arc<ManagedIndexSnapshot>>();
    let _ = std::thread::Builder::new()
        .name("brainiak-ann-worker".to_string())
        .spawn(move || {
            while let Ok(mut snapshot) = receiver.recv() {
                while let Ok(next) = receiver.try_recv() {
                    snapshot = next;
                }
                let result = IndexManager::publish_ann_generation(&store, &snapshot);
                let Ok(mut current) = state.write() else {
                    break;
                };
                if current.snapshot.revision != snapshot.revision {
                    continue;
                }
                match result {
                    Ok(Some(generation)) => {
                        current.status.ann_generation = Some(generation);
                        current.status.ann_pending = false;
                        current.status.ann_ready = true;
                        current.status.stale_reason = None;
                    }
                    Ok(None) => {
                        current.status.ann_generation = None;
                        current.status.ann_pending = false;
                        current.status.ann_ready = false;
                    }
                    Err(error) => {
                        current.status.ann_generation = None;
                        current.status.ann_pending = false;
                        current.status.ann_ready = false;
                        current.status.stale_reason =
                            Some(format!("ANN publication failed: {error}"));
                    }
                }
            }
        });
    sender
}

fn now_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

pub fn manifest_hash(manifest: &VectorSpaceManifest) -> Result<String> {
    let bytes = serde_json::to_vec(manifest)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::io::Write;

    struct TestEmbeddingProvider;

    #[async_trait]
    impl brainiak_models::EmbeddingProvider for TestEmbeddingProvider {
        async fn embed(
            &self,
            request: brainiak_models::EmbeddingRequest,
        ) -> anyhow::Result<brainiak_models::EmbeddingResponse> {
            Ok(brainiak_models::EmbeddingResponse {
                embeddings: request
                    .input
                    .iter()
                    .map(|input| {
                        if input.contains("second") {
                            vec![0.0, 1.0]
                        } else {
                            vec![1.0, 0.0]
                        }
                    })
                    .collect(),
                model: request.model,
                ..Default::default()
            })
        }
    }

    fn manifest() -> VectorSpaceManifest {
        VectorSpaceManifest {
            schema_version: 1,
            vector_space_id: "space".to_string(),
            workspace_id: "workspace".to_string(),
            project_id: None,
            provider_id: "provider".to_string(),
            provider_kind: "native".to_string(),
            model_id: "model".to_string(),
            model_revision: "revision".to_string(),
            quantization: None,
            dimension: 2,
            data_type: "f32".to_string(),
            pooling: "last_token".to_string(),
            normalization: "l2".to_string(),
            distance_metric: "cosine".to_string(),
            instruction_template: None,
            chunking_revision: "chunk".to_string(),
            parser_revision: "parser".to_string(),
            index_generation: 1,
        }
    }

    #[test]
    fn edit_creates_a_new_authoritative_revision() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::File::create(&file)
            .unwrap()
            .write_all(b"fn first() {}")
            .unwrap();
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            None,
            None,
        )
        .unwrap();
        let first = manager.snapshot();
        std::fs::write(&file, b"fn second() {}").unwrap();
        manager.queue_change(&file).unwrap();
        assert_eq!(manager.status().freshness, IndexFreshness::Pending);
        manager.reconcile_pending().unwrap();
        let second = manager.snapshot();
        assert!(second.revision > first.revision);
        assert!(
            second
                .index
                .symbols
                .iter()
                .any(|symbol| symbol.name == "second")
        );
        assert!(
            !second
                .index
                .symbols
                .iter()
                .any(|symbol| symbol.name == "first")
        );
    }

    #[test]
    fn incremental_reconciliation_persists_delta_and_notifies_consumers() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::write(&file, b"fn first() {}").unwrap();
        let persistence = directory.path().join("index.manager.bin");
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            Some(persistence.clone()),
            None,
        )
        .unwrap();
        let notifications = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let notifications_clone = notifications.clone();
        manager.set_invalidation_hook(Arc::new(move || {
            notifications_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));

        std::fs::write(&file, b"fn second() {}").unwrap();
        manager.queue_change(&file).unwrap();
        manager.reconcile_pending().unwrap();

        assert!(persistence.with_extension("delta.bin").is_file());
        assert!(notifications.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    }

    #[test]
    fn manifest_mismatch_is_rejected_at_manager_boundary() {
        let directory = tempfile::tempdir().unwrap();
        let active = manifest();
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            None,
            Some(active.clone()),
        )
        .unwrap();
        let mut incompatible = active;
        incompatible.dimension = 3;
        assert!(manager.compatible_manifest(&incompatible).is_err());
    }

    #[test]
    fn persisted_revision_restores_and_reconciles_changes_made_while_stopped() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::write(&file, b"fn before_restart() {}").unwrap();
        let persistence = directory.path().join("index.manager.bin");
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            Some(persistence.clone()),
            None,
        )
        .unwrap();
        let initial_revision = manager.snapshot().revision;
        drop(manager);

        std::fs::write(&file, b"fn after_restart() {}").unwrap();
        let reopened = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            Some(persistence),
            None,
        )
        .unwrap();
        assert_eq!(reopened.snapshot().revision, initial_revision);
        reopened.queue_change(&file).unwrap();
        let status = reopened.reconcile_pending().unwrap();
        assert_eq!(status.freshness, IndexFreshness::Fresh);
        assert!(status.revision > initial_revision);
        assert!(
            reopened
                .snapshot()
                .index
                .symbols
                .iter()
                .any(|symbol| symbol.name == "after_restart")
        );
    }

    #[test]
    fn failed_reconciliation_keeps_pending_paths_and_failure_state() {
        let directory = tempfile::tempdir().unwrap();
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            None,
            None,
        )
        .unwrap();
        let invalid_path = directory.path().join("directory");
        std::fs::create_dir(&invalid_path).unwrap();
        manager.queue_change(&invalid_path).unwrap();
        assert!(manager.reconcile_pending().is_err());
        let status = manager.status();
        assert_eq!(status.freshness, IndexFreshness::Failed);
        assert_eq!(status.pending_files, 1);
        assert!(status.stale_reason.is_some());
    }

    #[test]
    fn graph_update_reports_pending_then_ready() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::write(&file, b"fn graph_update() {}").unwrap();
        let manager = Arc::new(
            IndexManager::open(
                "workspace",
                vec![directory.path().to_string_lossy().to_string()],
                None,
                None,
            )
            .unwrap(),
        );
        let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let release = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started_clone = started.clone();
        let release_clone = release.clone();
        manager.set_graph_update_hook(Arc::new(move |_snapshot| {
            started_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            while !release_clone.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        }));

        manager.queue_change(&file).unwrap();
        manager.reconcile_pending().unwrap();
        let start_deadline = std::time::Instant::now() + Duration::from_secs(1);
        while !started.load(std::sync::atomic::Ordering::SeqCst)
            && std::time::Instant::now() < start_deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(started.load(std::sync::atomic::Ordering::SeqCst));
        assert!(manager.status().graph_pending);
        assert!(!manager.status().graph_ready);
        release.store(true, std::sync::atomic::Ordering::SeqCst);
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        while !manager.status().graph_ready && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(manager.status().graph_ready);
        assert!(!manager.status().graph_pending);
        assert!(manager.status().graph_error.is_none());
    }

    #[tokio::test]
    async fn rebuild_with_embedding_engine_persists_role_manifest() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::write(&file, b"fn embedded_role() {}").unwrap();
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            Some(directory.path().join("index.manager.bin")),
            None,
        )
        .unwrap();
        let engine = brainiak_models::EmbeddingEngine::new(
            Arc::new(TestEmbeddingProvider),
            brainiak_models::EmbeddingIdentity {
                provider_id: "test-provider".to_string(),
                provider_kind: "native".to_string(),
                model_id: "test-model".to_string(),
                model_revision: "test-revision".to_string(),
                vector_space_id: "test-space".to_string(),
            },
            1,
        )
        .unwrap();
        let status = manager
            .rebuild_with_embedding_engine(&engine, Some("project".to_string()), 8, false)
            .await
            .unwrap();
        assert_eq!(status.freshness, IndexFreshness::Fresh);
        assert!(manager.wait_for_ann(Duration::from_secs(1)).unwrap());
        let snapshot = manager.snapshot();
        assert_eq!(snapshot.index.file_embeddings.len(), 1);
        assert_eq!(snapshot.index.vector_manifest, snapshot.manifest);
        assert_eq!(
            snapshot.manifest.as_ref().unwrap().project_id.as_deref(),
            Some("project")
        );
        assert_eq!(
            snapshot.manifest.as_ref().unwrap().index_generation,
            status.revision
        );
        let results = manager.ann_search(&[1.0, 0.0], 1).unwrap();
        assert!(results.iter().any(|(id, _)| {
            id == &format!("file:{}", file.display())
                || id.starts_with(&format!("symbol:{}::", file.display()))
        }));
    }

    #[tokio::test]
    async fn manifest_change_persists_completed_migration_job() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::write(&file, b"fn migrate() {}").unwrap();
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            Some(directory.path().join("index.manager.bin")),
            Some(manifest()),
        )
        .unwrap();
        let engine = brainiak_models::EmbeddingEngine::new(
            Arc::new(TestEmbeddingProvider),
            brainiak_models::EmbeddingIdentity {
                provider_id: "new-provider".to_string(),
                provider_kind: "native".to_string(),
                model_id: "new-model".to_string(),
                model_revision: "new-revision".to_string(),
                vector_space_id: "new-space".to_string(),
            },
            1,
        )
        .unwrap();
        manager
            .rebuild_with_embedding_engine(&engine, None, 8, false)
            .await
            .unwrap();
        let job = manager.migration_job().unwrap().unwrap();
        assert_eq!(job.status, MigrationStatus::Completed);
        assert_eq!(job.from_generation, Some(1));
        assert_eq!(job.to_generation, manager.snapshot().revision);
        assert_eq!(job.rollback_generation, Some(1));
    }

    #[tokio::test]
    async fn pending_reconciliation_regenerates_changed_dense_vectors() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("lib.rs");
        std::fs::write(&file, b"fn first() {}").unwrap();
        let manager = IndexManager::open(
            "workspace",
            vec![directory.path().to_string_lossy().to_string()],
            Some(directory.path().join("index.manager.bin")),
            None,
        )
        .unwrap();
        let engine = brainiak_models::EmbeddingEngine::new(
            Arc::new(TestEmbeddingProvider),
            brainiak_models::EmbeddingIdentity {
                provider_id: "test-provider".to_string(),
                provider_kind: "native".to_string(),
                model_id: "test-model".to_string(),
                model_revision: "test-revision".to_string(),
                vector_space_id: "test-space".to_string(),
            },
            1,
        )
        .unwrap();
        manager
            .rebuild_with_embedding_engine(&engine, None, 8, false)
            .await
            .unwrap();
        let before = manager
            .snapshot()
            .index
            .file_embeddings
            .get(&file.to_string_lossy().to_string())
            .cloned()
            .unwrap();

        std::fs::write(&file, b"fn second() {}").unwrap();
        manager.queue_change(&file).unwrap();
        let status = manager
            .reconcile_pending_with_embedding_engine(&engine, 8)
            .await
            .unwrap();
        let after = manager
            .snapshot()
            .index
            .file_embeddings
            .get(&file.to_string_lossy().to_string())
            .cloned()
            .unwrap();
        assert_ne!(before, after);
        assert_eq!(after, vec![0.0, 1.0]);
        assert!(!status.ann_ready);
        assert!(manager.wait_for_ann(Duration::from_secs(1)).unwrap());
    }
}
