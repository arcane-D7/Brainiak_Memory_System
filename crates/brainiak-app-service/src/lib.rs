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
use brainiak_indexer::{IndexOptions, IndexOutput};
use brainiak_memory::{hybrid_search_episodes, search_workspace_memory_db};
use brainiak_storage::Storage;
use serde::{Deserialize, Serialize};
use std::path::Path;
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

    // ── Indexing ──────────────────────────────────────────────────────────

    /// Start indexing a workspace.  Runs synchronously (caller may wrap in
    /// `spawn_blocking` for large workspaces).
    pub fn start_indexing(
        storage: &Storage,
        workspace_id: &str,
        base_dir: &Path,
        cache_path: Option<&Path>,
    ) -> Result<IndexJob> {
        let ws = AppService::get_workspace(storage, workspace_id)?
            .ok_or_else(|| ServiceError::NotFound(workspace_id.to_string()))?;

        let opts = IndexOptions {
            cache_path: cache_path.map(|p| p.to_path_buf()),
            brainiak_ignore: true,
        };

        let output = brainiak_indexer::build_index_with_options(&ws.roots, &opts)
            .map_err(ServiceError::Indexer)?;

        let file_count = output.files.len();
        let symbol_count = output.symbols.len();

        // Persist index to disk
        let index_path = base_dir
            .join("workspaces")
            .join(workspace_id)
            .join("index.json");
        if let Some(parent) = index_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let save = serde_json::to_vec_pretty(&serde_json::json!({ "index": output }))?;
        std::fs::write(&index_path, save)?;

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

        let index_path = base_dir
            .join("workspaces")
            .join(workspace_id)
            .join("index.json");
        let has_index = index_path.exists();

        let (file_count, symbol_count) = if has_index {
            let raw = std::fs::read_to_string(&index_path)?;
            let val: serde_json::Value = serde_json::from_str(&raw)?;
            if let Some(idx) = val.get("index") {
                let files = idx["files"].as_array().map(|a| a.len()).unwrap_or(0);
                let symbols = idx["symbols"].as_array().map(|a| a.len()).unwrap_or(0);
                (files, symbols)
            } else {
                (0, 0)
            }
        } else {
            (0, 0)
        };

        Ok(IndexStatus {
            workspace_id: ws.id,
            has_index,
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

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::{RuntimeMode, StorageMode};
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
        let db_str = db_path.to_string_lossy().to_owned();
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
}
