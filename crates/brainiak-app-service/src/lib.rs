//! Brainiak Application Service Layer (L3)
//!
//! This crate provides the application service layer that sits between
//! the API handlers (L4) and the domain crates (L2).
//!
//! The service layer orchestrates business logic across multiple domain
//! crates, providing a clean API for the HTTP handlers to call.
//!
//! # Pattern
//!
//! Each service method takes `&Storage` as a first argument so callers
//! can pass any connection (pooled, owned, test, etc.).  This avoids
//! coupling the service layer to a specific pool type or connection
//! lifecycle.

use brainiak_backup::BackupManifest;
use brainiak_core::Workspace;
use brainiak_indexer::{IndexOutput, index_manager::IndexManager};
use brainiak_memory::{hybrid_search_episodes, search_workspace_memory_db};
use brainiak_models::{
    BrainiakRole, EmbeddingEngine, EmbeddingIdentity, ModelClientEmbeddingProvider, ModelFormat,
    PythonCompatibilityEmbeddingProvider, create_client,
};
use brainiak_storage::Storage;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Error, Debug)]
pub enum ServiceError {
    #[error("storage error: {0}")]
    Storage(#[from] anyhow::Error),

    #[error("indexer error: {0}")]
    Indexer(#[from] brainiak_indexer::IndexerError),

    #[error("memory error: {0}")]
    Memory(#[from] brainiak_memory::MemoryError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serde error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("backup error: {0}")]
    Backup(String),

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, ServiceError>;

// ---------------------------------------------------------------------------
// Service result types
// ---------------------------------------------------------------------------

/// A summary of an indexing job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexJob {
    pub workspace_id: String,
    pub files_indexed: usize,
    pub symbols_found: usize,
}

/// The status of a workspace index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexStatus {
    pub workspace_id: String,
    pub has_index: bool,
    pub file_count: usize,
    pub symbol_count: usize,
}

/// A memory search result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySearchResult {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub summary: String,
    pub relevance: f64,
}

/// A generated context pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextPack {
    pub workspace_id: String,
    pub files: Vec<String>,
    pub symbols: Vec<String>,
    pub snippets: Vec<String>,
}

// ---------------------------------------------------------------------------
// AppService
// ---------------------------------------------------------------------------

/// The application service layer.
///
/// Stateless — all methods take a `&Storage` reference so callers control
/// connection lifecycle (pooled, owned, test, etc.).
pub struct AppService;

impl AppService {
    // ── Workspace management ──────────────────────────────────────────────

    /// Create a new workspace.
    pub fn create_workspace(storage: &Storage, workspace: &Workspace) -> Result<()> {
        storage
            .create_workspace(workspace)
            .map_err(ServiceError::Storage)
    }

    /// List all workspaces.
    pub fn list_workspaces(storage: &Storage) -> Result<Vec<Workspace>> {
        storage.list_workspaces().map_err(ServiceError::Storage)
    }

    /// Delete a workspace by ID.
    pub fn delete_workspace(storage: &Storage, id: &str) -> Result<()> {
        storage.delete_workspace(id).map_err(ServiceError::Storage)
    }

    /// Build the embedding engine selected by the workspace configuration.
    ///
    /// Remote providers come from the persisted provider configuration. The
    /// Python adapter is available only through an explicit compatibility
    /// policy and never enables model downloads implicitly.
    pub fn configured_embedding_engine(
        storage: &Storage,
        workspace_id: &str,
        fallback_policy: Option<&str>,
        allow_model_download: bool,
    ) -> Result<Option<EmbeddingEngine>> {
        let binding = storage
            .get_role_binding(workspace_id, BrainiakRole::Embedding)
            .map_err(|error| ServiceError::Other(error.to_string()))?;
        if binding.as_ref().is_some_and(|binding| !binding.enabled) {
            return Ok(None);
        }

        if let Some(binding) = binding.as_ref() {
            let recipe = storage
                .get_latest_model_recipe(&binding.model_id)
                .map_err(|error| ServiceError::Other(error.to_string()))?
                .ok_or_else(|| {
                    ServiceError::Other(format!(
                        "enabled embedding role '{}' has no registered recipe",
                        binding.model_id
                    ))
                })?;
            if recipe.format == ModelFormat::RemoteOpenAiCompatible {
                return Err(ServiceError::Other(
                    "remote embedding roles must use provider configuration".to_string(),
                ));
            }
            let installed = storage
                .get_installed_model_state(&binding.model_id, &recipe.id)
                .map_err(|error| ServiceError::Other(error.to_string()))?
                .filter(|state| state.enabled && state.installed && state.verified)
                .ok_or_else(|| {
                    ServiceError::Other(format!(
                        "enabled embedding role '{}' is not backed by a verified installation",
                        binding.model_id
                    ))
                })?;
            let install_path = installed.install_path.ok_or_else(|| {
                ServiceError::Other(format!(
                    "enabled embedding role '{}' has no install path",
                    binding.model_id
                ))
            })?;
            let provider_selection = native_provider_selection(Some(&binding.execution_policy))
                .map_err(|error| ServiceError::Other(error.to_string()))?;
            let allow_provider_fallback = binding.execution_policy.allow_fallback;
            let provider =
                brainiak_local_models::embedding::NativeEmbeddingProvider::new_with_provider(
                    recipe.clone(),
                    std::path::PathBuf::from(install_path),
                    32,
                    512,
                    provider_selection,
                    allow_provider_fallback,
                )
                .map_err(|error| ServiceError::Other(error.to_string()))?;
            let engine = provider
                .into_engine(
                    "native-installed",
                    format!("native:{}:{}", recipe.id, recipe.revision),
                    1,
                )
                .map_err(|error| ServiceError::Other(error.to_string()))?;
            return Ok(Some(engine));
        }

        if let Some(provider_id) = storage
            .get_embedding_provider_id()
            .map_err(|error| ServiceError::Other(error.to_string()))?
        {
            let stored = storage
                .get_model_provider(&provider_id)
                .map_err(|error| ServiceError::Other(error.to_string()))?
                .ok_or_else(|| {
                    ServiceError::Other(format!(
                        "embedding provider '{provider_id}' is not registered"
                    ))
                })?;
            let config = brainiak_storage::stored_to_provider_config(&stored).ok_or_else(|| {
                ServiceError::Other(
                    "stored embedding provider configuration is invalid".to_string(),
                )
            })?;
            let model = storage
                .get_embedding_model()
                .map_err(|error| ServiceError::Other(error.to_string()))?
                .or(config.default_model.clone())
                .ok_or_else(|| {
                    ServiceError::Other(
                        "embedding provider has no configured model for the embedding role"
                            .to_string(),
                    )
                })?;
            let provider_kind = serde_json::to_string(&config.kind)
                .map_err(|error| ServiceError::Other(error.to_string()))?
                .trim_matches('"')
                .to_string();
            let client = create_client(config)?;
            let provider = Arc::new(ModelClientEmbeddingProvider::new(Arc::from(client)));
            return EmbeddingEngine::new(
                provider,
                EmbeddingIdentity {
                    provider_id: provider_id.clone(),
                    provider_kind,
                    model_id: model.clone(),
                    model_revision: "remote-provider-config".to_string(),
                    vector_space_id: format!("remote:{provider_id}:{model}"),
                },
                1,
            )
            .map(Some)
            .map_err(ServiceError::Storage);
        }

        if matches!(
            fallback_policy,
            Some("native_then_python") | Some("python_only")
        ) {
            let provider = Arc::new(PythonCompatibilityEmbeddingProvider::new(
                allow_model_download,
            ));
            return EmbeddingEngine::new(
                provider,
                EmbeddingIdentity {
                    provider_id: "python-compatibility".to_string(),
                    provider_kind: "python_compatibility".to_string(),
                    model_id: "all-MiniLM-L6-v2".to_string(),
                    model_revision: "compatibility".to_string(),
                    vector_space_id: "python-compatibility:all-MiniLM-L6-v2:384".to_string(),
                },
                1,
            )
            .map(Some)
            .map_err(ServiceError::Storage);
        }

        Ok(None)
    }

    /// Rebuild a workspace index through the configured embedding role when
    /// one is available, otherwise use the explicit offline index path.
    pub async fn rebuild_index_with_embedding_role(
        storage: &Storage,
        workspace_id: &str,
        base_dir: &Path,
        fallback_policy: Option<&str>,
        allow_model_download: bool,
    ) -> Result<IndexJob> {
        let workspace = AppService::get_workspace(storage, workspace_id)?
            .ok_or_else(|| ServiceError::NotFound(workspace_id.to_string()))?;
        let persistence_path = base_dir
            .join("workspaces")
            .join(workspace_id)
            .join("index.manager.bin");
        let manager =
            IndexManager::open(workspace_id, workspace.roots, Some(persistence_path), None)
                .map_err(ServiceError::Indexer)?;
        let engine = Self::configured_embedding_engine(
            storage,
            workspace_id,
            fallback_policy,
            allow_model_download,
        )?;
        Self::rebuild_manager_index_with_engine(workspace_id, &manager, engine, false).await
    }

    /// Rebuild an already-open authoritative manager through the configured
    /// embedding role. This is used by API/CLI surfaces that own a cached
    /// manager and must not create a parallel index lifecycle.
    pub async fn rebuild_manager_index_with_embedding_role(
        storage: &Storage,
        workspace_id: &str,
        manager: &IndexManager,
        fallback_policy: Option<&str>,
        allow_model_download: bool,
        full: bool,
    ) -> Result<IndexJob> {
        let engine = Self::configured_embedding_engine(
            storage,
            workspace_id,
            fallback_policy,
            allow_model_download,
        )?;
        Self::rebuild_manager_index_with_engine(workspace_id, manager, engine, full).await
    }

    /// Rebuild an authoritative manager after provider selection has completed.
    /// Keeping this phase storage-free makes it safe to call from `Send`
    /// request handlers.
    pub async fn rebuild_manager_index_with_engine(
        workspace_id: &str,
        manager: &IndexManager,
        engine: Option<EmbeddingEngine>,
        full: bool,
    ) -> Result<IndexJob> {
        if let Some(engine) = engine {
            manager
                .rebuild_with_embedding_engine(&engine, None, 32, full)
                .await
                .map_err(ServiceError::Indexer)?;
        } else {
            manager
                .reconcile_all_with_mode(full)
                .map_err(ServiceError::Indexer)?;
        }
        let snapshot = manager.snapshot();
        Ok(IndexJob {
            workspace_id: workspace_id.to_string(),
            files_indexed: snapshot.index.files.len(),
            symbols_found: snapshot.index.symbols.len(),
        })
    }

    // ── Indexing ──────────────────────────────────────────────────────────

    /// Start indexing a workspace.  Runs synchronously (caller may wrap in
    /// `spawn_blocking` for large workspaces).
    pub fn start_indexing(
        storage: &Storage,
        workspace_id: &str,
        base_dir: &Path,
        cache_path: Option<&Path>,
    ) -> Result<IndexJob> {
        let workspace = AppService::get_workspace(storage, workspace_id)?
            .ok_or_else(|| ServiceError::NotFound(workspace_id.to_string()))?;

        let persistence_path = cache_path
            .map(|path| path.with_file_name("index.manager.bin"))
            .unwrap_or_else(|| {
                base_dir
                    .join("workspaces")
                    .join(workspace_id)
                    .join("index.manager.bin")
            });
        let manager =
            IndexManager::open(workspace_id, workspace.roots, Some(persistence_path), None)
                .map_err(ServiceError::Indexer)?;
        let engine = Self::configured_embedding_engine(storage, workspace_id, None, false)?;
        let runtime = tokio::runtime::Runtime::new().map_err(|error| {
            ServiceError::Other(format!("failed to create indexing runtime: {error}"))
        })?;
        runtime.block_on(Self::rebuild_manager_index_with_engine(
            workspace_id,
            &manager,
            engine,
            false,
        ))?;
        let snapshot = manager.snapshot();
        let output = snapshot.index.as_ref();

        let file_count = output.files.len();
        let symbol_count = output.symbols.len();

        // Persist index to disk
        Ok(IndexJob {
            workspace_id: workspace_id.to_string(),
            files_indexed: file_count,
            symbols_found: symbol_count,
        })
    }

    /// Get indexing status for a workspace.
    pub fn get_index_status(
        storage: &Storage,
        workspace_id: &str,
        base_dir: &Path,
    ) -> Result<IndexStatus> {
        let ws = AppService::get_workspace(storage, workspace_id)?
            .ok_or_else(|| ServiceError::NotFound(workspace_id.to_string()))?;

        let persistence_path = base_dir
            .join("workspaces")
            .join(workspace_id)
            .join("index.manager.bin");
        let manager = IndexManager::open(workspace_id, ws.roots, Some(persistence_path), None)
            .map_err(ServiceError::Indexer)?;
        let snapshot = manager.snapshot();
        let (file_count, symbol_count) = (snapshot.index.files.len(), snapshot.index.symbols.len());

        Ok(IndexStatus {
            workspace_id: ws.id,
            has_index: file_count > 0 || symbol_count > 0,
            file_count,
            symbol_count,
        })
    }

    // ── Memory ────────────────────────────────────────────────────────────

    /// Search memory episodes for a workspace.
    pub fn search_memory(
        db_path: &str,
        workspace_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MemorySearchResult>> {
        let episodes = search_workspace_memory_db(db_path, workspace_id, query, limit)
            .map_err(ServiceError::Memory)?;

        let results: Vec<MemorySearchResult> = episodes
            .into_iter()
            .map(|ep| MemorySearchResult {
                id: ep.id,
                workspace_id: workspace_id.to_string(),
                title: ep.title,
                summary: ep.summary,
                relevance: 0.0,
            })
            .collect();

        Ok(results)
    }

    /// Search memory using hybrid search (BM25 + vector).
    pub fn hybrid_search_memory(
        db_path: &str,
        workspace_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MemorySearchResult>> {
        let episodes = hybrid_search_episodes(db_path, workspace_id, query, None, limit)
            .map_err(ServiceError::Memory)?;

        let results: Vec<MemorySearchResult> = episodes
            .into_iter()
            .map(|se| MemorySearchResult {
                id: se.episode.id,
                workspace_id: workspace_id.to_string(),
                title: se.episode.title,
                summary: se.episode.summary,
                relevance: se.score as f64,
            })
            .collect();

        Ok(results)
    }

    // ── Context pack ──────────────────────────────────────────────────────

    /// Generate a context pack for a workspace given a query.
    /// Gathers matching files and symbols from the index.
    pub fn generate_context_pack(
        _storage: &Storage,
        workspace_id: &str,
        base_dir: &Path,
        query: &str,
    ) -> Result<ContextPack> {
        let index_path = base_dir
            .join("workspaces")
            .join(workspace_id)
            .join("index.json");

        let output: IndexOutput = if index_path.exists() {
            let raw = std::fs::read_to_string(&index_path)?;
            let val: serde_json::Value = serde_json::from_str(&raw)?;
            serde_json::from_value(val["index"].clone()).unwrap_or_default()
        } else {
            IndexOutput::default()
        };

        let lower = query.to_lowercase();

        // Filter files whose path contains the query
        let matching_files: Vec<String> = output
            .files
            .iter()
            .filter(|f| f.to_lowercase().contains(&lower))
            .cloned()
            .collect();

        // Filter symbols whose name contains the query
        let matching_symbols: Vec<String> = output
            .symbols
            .iter()
            .filter(|s| s.name.to_lowercase().contains(&lower))
            .map(|s| format!("{} ({} in {})", s.name, s.kind, s.file))
            .collect();

        // Collect up to 5 snippet lines per matching file
        let mut snippets = Vec::new();
        for file in matching_files.iter().take(5) {
            if let Ok(content) = std::fs::read_to_string(Path::new(file)) {
                let lines: Vec<&str> = content.lines().collect();
                let start = lines.len().saturating_sub(5);
                let snippet: String = lines[start..].join("\n");
                snippets.push(format!("── {file} ──\n{snippet}"));
            }
        }

        Ok(ContextPack {
            workspace_id: workspace_id.to_string(),
            files: matching_files,
            symbols: matching_symbols,
            snippets,
        })
    }

    // ── Backup ────────────────────────────────────────────────────────────

    /// Create an encrypted backup of a workspace's memory data.
    pub fn create_backup(
        _storage: &Storage,
        workspace_id: &str,
        base_dir: &Path,
        key_path: &Path,
    ) -> Result<BackupManifest> {
        let key = brainiak_backup::load_or_create_backup_key(key_path)
            .map_err(|e| ServiceError::Backup(e.to_string()))?;
        let nonce = brainiak_backup::generate_nonce();
        let ws_memory = base_dir
            .join("workspaces")
            .join(workspace_id)
            .join("memory.json");
        let payload = std::fs::read(ws_memory).unwrap_or_else(|_| b"{}".to_vec());
        let (manifest, encrypted) =
            brainiak_backup::create_backup_payload(workspace_id, &payload, &key, &nonce)
                .map_err(|e| ServiceError::Backup(e.to_string()))?;

        let blob = brainiak_backup::export_encrypted_base64(&encrypted);
        let backup_dir = base_dir.join("backups");
        std::fs::create_dir_all(&backup_dir)?;
        let save = serde_json::to_vec_pretty(&serde_json::json!({
            "manifest": manifest,
            "payload": blob,
        }))?;
        std::fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
        std::fs::write(
            backup_dir.join(format!("{}_latest.json", workspace_id)),
            &save,
        )?;

        Ok(manifest)
    }

    // ── Helpers ───────────────────────────────────────────────────────────

    fn get_workspace(storage: &Storage, id: &str) -> Result<Option<Workspace>> {
        storage.get_workspace(id).map_err(ServiceError::Storage)
    }
}

fn native_provider_selection(
    policy: Option<&brainiak_models::ExecutionPolicy>,
) -> anyhow::Result<Option<brainiak_local_models::provider_catalog::ProviderSelection>> {
    let Some(policy) = policy else {
        return Ok(None);
    };
    let mut providers = Vec::new();
    if let Some(preferred) = policy.preferred_provider.as_deref() {
        providers.push(preferred.trim().to_ascii_uppercase());
    }
    providers.extend(
        policy
            .fallback_providers
            .iter()
            .map(|provider| provider.trim().to_ascii_uppercase()),
    );
    providers.retain(|provider| !provider.is_empty());
    if providers.is_empty() {
        return Ok(None);
    }
    let selection = if providers.len() == 1 {
        providers[0].parse::<brainiak_local_models::provider_catalog::ProviderSelection>()?
    } else {
        brainiak_local_models::provider_catalog::ProviderSelection::parse(&format!(
            "AUTO:{}",
            providers.join(",")
        ))?
    };
    Ok(Some(selection))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig, RuntimeMode, StorageMode};
    use brainiak_models::{
        ArtifactFile, BrainiakRole, ExecutionPolicy, HardwareRequirements, LoadPolicy,
        ModelCapability, ModelDescriptor, ModelFormat, ModelRecipe, ModelTestLevel, ResourceBudget,
        ResourceEstimate, RoleBinding, RuntimeRequirement,
    };
    use chrono::Utc;

    /// Open an in-memory Storage for testing.
    fn test_storage() -> Storage {
        Storage::open(":memory:").expect("in-memory storage")
    }

    #[test]
    fn test_app_service_create_workspace() {
        let storage = test_storage();
        let ws = Workspace {
            id: "ws-test-1".to_string(),
            name: "Test Workspace".to_string(),
            roots: vec!["/tmp/test".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: RuntimeMode::ExternalIdeSubagent,
            created_at: Utc::now(),
        };
        AppService::create_workspace(&storage, &ws).unwrap();

        let list = AppService::list_workspaces(&storage).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "ws-test-1");
        assert_eq!(list[0].name, "Test Workspace");
    }

    #[test]
    fn test_app_service_list_workspaces_empty() {
        let storage = test_storage();
        let list = AppService::list_workspaces(&storage).unwrap();
        assert!(list.is_empty());
    }

    #[test]
    fn test_app_service_delete_workspace() {
        let storage = test_storage();
        let ws = Workspace {
            id: "ws-del-1".to_string(),
            name: "To Delete".to_string(),
            roots: vec![],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: RuntimeMode::DeterministicOnly,
            created_at: Utc::now(),
        };
        AppService::create_workspace(&storage, &ws).unwrap();
        assert_eq!(AppService::list_workspaces(&storage).unwrap().len(), 1);

        AppService::delete_workspace(&storage, "ws-del-1").unwrap();
        assert!(AppService::list_workspaces(&storage).unwrap().is_empty());
    }

    #[test]
    fn test_app_service_get_workspace_not_found() {
        let storage = test_storage();
        // Calling get_workspace via a helper path
        let found = storage.get_workspace("nonexistent").unwrap();
        assert!(found.is_none());
    }

    #[test]
    fn test_app_service_search_memory_empty() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let db_str = db_path.to_string_lossy().into_owned();
        // Initialize a real Storage instance so tables are created
        let _storage = Storage::open(&db_str).expect("storage with migrations");
        let results = AppService::search_memory(&db_str, "ws-1", "", 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn test_app_service_index_status_no_index() {
        let storage = test_storage();
        let ws = Workspace {
            id: "ws-idx-1".to_string(),
            name: "Index Test".to_string(),
            roots: vec!["/nonexistent/path".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: RuntimeMode::DeterministicOnly,
            created_at: Utc::now(),
        };
        AppService::create_workspace(&storage, &ws).unwrap();

        let dir = tempfile::tempdir().unwrap();
        let status = AppService::get_index_status(&storage, "ws-idx-1", dir.path()).unwrap();
        assert!(!status.has_index);
        assert_eq!(status.file_count, 0);
    }

    #[test]
    fn configured_embedding_engine_uses_persisted_remote_role() {
        let storage = test_storage();
        let config = RemoteModelProviderConfig {
            id: "remote-embedding".to_string(),
            kind: ModelProviderKind::OpenAiCompatible,
            base_url: "https://example.test/v1".to_string(),
            chat_path: "/chat/completions".to_string(),
            embed_path: "/embeddings".to_string(),
            models_path: None,
            api_key_secret_ref: None,
            default_model: Some("embedding-model".to_string()),
            supports_tool_calls: false,
            supports_streaming: false,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: Utc::now(),
        };
        storage
            .save_model_provider(&brainiak_storage::provider_config_to_stored(&config))
            .unwrap();
        storage.set_embedding_provider_id(&config.id).unwrap();
        storage.set_embedding_model("embedding-model").unwrap();

        let engine = AppService::configured_embedding_engine(&storage, "workspace", None, false)
            .unwrap()
            .unwrap();
        assert_eq!(engine.identity().provider_id, "remote-embedding");
        assert_eq!(engine.identity().model_id, "embedding-model");
        assert_eq!(
            engine.identity().vector_space_id,
            "remote:remote-embedding:embedding-model"
        );
    }

    #[test]
    fn configured_embedding_engine_requires_explicit_python_fallback() {
        let storage = test_storage();
        assert!(
            AppService::configured_embedding_engine(&storage, "workspace", None, false)
                .unwrap()
                .is_none()
        );
        let engine = AppService::configured_embedding_engine(
            &storage,
            "workspace",
            Some("python_only"),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(engine.identity().provider_id, "python-compatibility");
        assert_eq!(engine.identity().provider_kind, "python_compatibility");
    }

    #[test]
    fn native_provider_selection_preserves_preferred_and_fallback_order() {
        let policy = ExecutionPolicy {
            preferred_provider: Some("npu".to_string()),
            fallback_providers: vec!["gpu".to_string(), "cpu".to_string()],
            allow_fallback: true,
        };
        let selection = native_provider_selection(Some(&policy)).unwrap().unwrap();
        assert_eq!(
            selection,
            brainiak_local_models::provider_catalog::ProviderSelection::Auto(vec![
                brainiak_local_models::provider_catalog::Accelerator::Npu,
                brainiak_local_models::provider_catalog::Accelerator::Gpu,
                brainiak_local_models::provider_catalog::Accelerator::Cpu,
            ])
        );
    }

    #[test]
    fn configured_native_role_fails_closed_without_executable_runtime() {
        let storage = test_storage();
        let descriptor = ModelDescriptor {
            id: "local-embedding".to_string(),
            display_name: "Local embedding".to_string(),
            publisher: "test".to_string(),
            capabilities: vec![ModelCapability::Embedding],
            languages: vec!["en".to_string()],
            supports_code: true,
            parameter_count: None,
            context_tokens: Some(128),
            native_dimension: Some(2),
            supported_dimensions: vec![2],
            pooling: Some("last_token".to_string()),
            normalization: Some("l2".to_string()),
            quantization: None,
            license: "Apache-2.0".to_string(),
            limitations: vec![],
            test_levels: vec![ModelTestLevel::UpstreamTested],
        };
        let recipe = ModelRecipe {
            id: "local-embedding-onnx".to_string(),
            model_id: descriptor.id.clone(),
            format: ModelFormat::Onnx,
            revision: "test-revision".to_string(),
            runtime: RuntimeRequirement {
                name: "onnxruntime".to_string(),
                minimum_version: None,
            },
            execution_providers: vec!["cpu".to_string()],
            artifacts: vec![ArtifactFile {
                path: "model.onnx".to_string(),
                sha256: "a".repeat(64),
                size_bytes: 1,
                source_url: None,
            }],
            download: ResourceEstimate {
                bytes: 1,
                provenance: "test".to_string(),
            },
            installed: ResourceEstimate {
                bytes: 1,
                provenance: "test".to_string(),
            },
            peak_ram: ResourceEstimate {
                bytes: 1,
                provenance: "test".to_string(),
            },
            hardware: HardwareRequirements {
                cpu: true,
                ..Default::default()
            },
            smoke_test: None,
            test_levels: vec![],
            setup_hint: None,
        };
        storage.save_model_descriptor(&descriptor).unwrap();
        storage.save_model_recipe(&recipe).unwrap();
        storage
            .set_installed_model_state(&brainiak_storage::model_registry::InstalledModelState {
                model_id: descriptor.id.clone(),
                recipe_id: recipe.id.clone(),
                revision: recipe.revision.clone(),
                install_path: Some("missing-install".to_string()),
                downloaded: true,
                verified: true,
                installed: true,
                enabled: true,
                failed: false,
                failure_code: None,
                failure_detail: None,
                accepted_license: Some(descriptor.license.clone()),
                updated_at: Utc::now().to_rfc3339(),
            })
            .unwrap();
        storage
            .save_role_binding(
                "workspace",
                &RoleBinding {
                    role: BrainiakRole::Embedding,
                    model_id: descriptor.id,
                    enabled: true,
                    required: true,
                    load_policy: LoadPolicy::OnDemand,
                    execution_policy: ExecutionPolicy {
                        preferred_provider: Some("cpu".to_string()),
                        fallback_providers: vec![],
                        allow_fallback: false,
                    },
                    resource_budget: ResourceBudget {
                        max_loaded_models: 1,
                        max_ram_bytes: 1,
                        max_disk_bytes: 1,
                        max_batch_size: 1,
                    },
                    data_flow: brainiak_models::DataFlowPolicy::LocalOnly,
                },
            )
            .unwrap();
        let result = AppService::configured_embedding_engine(&storage, "workspace", None, false);
        assert!(result.is_err());
    }
}
