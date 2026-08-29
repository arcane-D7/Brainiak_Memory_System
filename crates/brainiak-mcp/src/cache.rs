//! In-memory index cache with filesystem watcher invalidation.
//!
//! Owns the workspace-scoped index managers used by MCP tool calls.

use brainiak_core::ToolError;
use brainiak_indexer::index_manager::IndexManager;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// Global manager cache: workspace_id → authoritative IndexManager.
static INDEX_MANAGERS: OnceLock<RwLock<HashMap<String, Arc<IndexManager>>>> = OnceLock::new();
/// Compatibility cache for callers that reference an unregistered workspace.
static EMPTY_INDEX_CACHE: OnceLock<RwLock<HashMap<String, Arc<brainiak_indexer::IndexOutput>>>> =
    OnceLock::new();

fn index_managers() -> &'static RwLock<HashMap<String, Arc<IndexManager>>> {
    INDEX_MANAGERS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn empty_index_cache() -> &'static RwLock<HashMap<String, Arc<brainiak_indexer::IndexOutput>>> {
    EMPTY_INDEX_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn open_manager(base_dir: &str, workspace_id: &str) -> anyhow::Result<Arc<IndexManager>> {
    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())?;
    let workspace = storage
        .get_workspace(workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;
    if workspace.roots.is_empty() {
        return Err(anyhow::anyhow!("workspace has no roots: {workspace_id}"));
    }
    let workspace_dir = std::path::Path::new(base_dir)
        .join("workspaces")
        .join(workspace_id);
    let persistence_path = workspace_dir.join("index.manager.bin");
    let manager = Arc::new(IndexManager::open(
        workspace_id,
        workspace.roots,
        Some(persistence_path),
        None,
    )?);
    let cache_workspace_id = workspace_id.to_string();
    manager.set_invalidation_hook(Arc::new(move || {
        crate::tools::search::invalidate_bm25_cache(&cache_workspace_id);
        crate::kv_cache::kv_cache().invalidate_workspace(&cache_workspace_id);
    }));
    let graph_workspace_id = workspace_id.to_string();
    let graph_base_dir = base_dir.to_string();
    manager.set_graph_update_hook(Arc::new(move |snapshot| {
        let workspace_id = graph_workspace_id.clone();
        let base_dir = graph_base_dir.clone();
        let db_path = std::path::Path::new(&base_dir).join("auth.db");
        let memory = brainiak_memory::load_graph_db(&db_path.to_string_lossy(), &workspace_id)
            .map_err(|error| error.to_string())?;
        let graph = brainiak_graph::build_workspace_graph(&workspace_id, &snapshot.index, &memory);
        let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy())
            .map_err(|error| error.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        for node in &graph.nodes {
            let stored = brainiak_storage::StoredGraphNode {
                id: node.id.clone(),
                workspace_id: node.workspace_id.clone(),
                kind: format!("{:?}", node.kind).to_lowercase(),
                label: node.label.clone(),
                path: node.path.clone(),
                evidence_level: format!("{:?}", node.evidence_level).to_lowercase(),
                metadata_json: node.metadata.to_string(),
                updated_at: now.clone(),
            };
            storage
                .upsert_graph_node(&stored)
                .map_err(|error| error.to_string())?;
        }
        for edge in &graph.edges {
            let stored = brainiak_storage::StoredGraphEdge {
                id: edge.id.clone(),
                workspace_id: edge.workspace_id.clone(),
                source_id: edge.source_id.clone(),
                target_id: edge.target_id.clone(),
                kind: format!("{:?}", edge.kind).to_lowercase(),
                weight: edge.weight,
                metadata_json: edge.metadata.to_string(),
                created_at: now.clone(),
            };
            storage
                .upsert_graph_edge(&stored)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }));
    manager.start_watching()?;
    Ok(manager)
}

/// Return the authoritative manager for a registered workspace.
pub fn get_or_load_manager(
    base_dir: &str,
    workspace_id: &str,
) -> Result<Arc<IndexManager>, ToolError> {
    {
        let read = index_managers()
            .read()
            .map_err(|error| ToolError::Internal(error.to_string()))?;
        if let Some(manager) = read.get(workspace_id) {
            return Ok(manager.clone());
        }
    }

    let manager = open_manager(base_dir, workspace_id)
        .map_err(|error| ToolError::Internal(error.to_string()))?;
    let mut write = index_managers()
        .write()
        .map_err(|error| ToolError::Internal(error.to_string()))?;
    Ok(write
        .entry(workspace_id.to_string())
        .or_insert_with(|| manager.clone())
        .clone())
}

/// Get a cached index for a workspace, loading/building it if not cached.
///
/// The returned `Arc` is the current snapshot owned by the workspace manager.
pub fn get_or_load_index(
    base_dir: &str,
    workspace_id: &str,
) -> Result<Arc<brainiak_indexer::IndexOutput>, ToolError> {
    match get_or_load_manager(base_dir, workspace_id) {
        Ok(manager) => Ok(manager.snapshot().index.clone()),
        Err(_) => {
            let mut empty = empty_index_cache()
                .write()
                .map_err(|error| ToolError::Internal(error.to_string()))?;
            Ok(empty
                .entry(workspace_id.to_string())
                .or_insert_with(|| Arc::new(brainiak_indexer::IndexOutput::default()))
                .clone())
        }
    }
}

/// Invalidate (remove) the cached index for a specific workspace.
///
/// The next call to [`get_or_load_index`] for this workspace will reload it.
/// Also invalidates the BM25 cache and KV cache for this workspace.
pub fn invalidate_index(workspace_id: &str) {
    let cache = index_managers();
    if let Ok(mut write) = cache.write() {
        write.remove(workspace_id);
    }
    if let Ok(mut empty) = empty_index_cache().write() {
        empty.remove(workspace_id);
    }
    // Also invalidate BM25 cache
    crate::tools::search::invalidate_bm25_cache(workspace_id);
    // Also invalidate unified KV cache
    crate::kv_cache::kv_cache().invalidate_workspace(workspace_id);
}

/// Clear all cached managers, stopping their watcher guards on drop.
pub fn clear_index_cache() {
    let cache = index_managers();
    if let Ok(mut write) = cache.write() {
        write.clear();
    }
    if let Ok(mut empty) = empty_index_cache().write() {
        empty.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

    /// Helper: use a unique workspace prefix per test to avoid cross-test
    /// interference on the global cache.
    fn test_key(name: &str) -> String {
        let pid = std::process::id();
        format!("ut_{pid}_{name}")
    }

    #[test]
    fn test_index_cache_get_or_load_returns_same_arc() {
        let _lock = CACHE_TEST_LOCK.lock().unwrap();
        let ws = test_key("same_arc");
        let base = ".";

        // First call loads (fallback to default IndexOutput)
        let index1 = get_or_load_index(base, &ws).expect("first load should succeed");
        // Second call should return cached (same Arc)
        let index2 = get_or_load_index(base, &ws).expect("second load should succeed");
        assert!(
            Arc::ptr_eq(&index1, &index2),
            "second call should return cached Arc"
        );
    }

    #[test]
    fn test_index_cache_invalidate_triggers_reload() {
        let _lock = CACHE_TEST_LOCK.lock().unwrap();
        let ws = test_key("invalidate");
        let base = ".";

        let index1 = get_or_load_index(base, &ws).expect("first load should succeed");
        invalidate_index(&ws);
        let index2 = get_or_load_index(base, &ws).expect("reload after invalidate should succeed");
        // After invalidation, should be a new Arc (reloaded, even if both are default)
        assert!(
            !Arc::ptr_eq(&index1, &index2),
            "after invalidate, should reload and get new Arc"
        );
    }

    #[test]
    fn test_index_cache_clear_empties_cache() {
        let _lock = CACHE_TEST_LOCK.lock().unwrap();
        let ws = test_key("clear");
        let base = ".";

        get_or_load_index(base, &ws).expect("first load should succeed");
        clear_index_cache();
        let cache = index_managers();
        let read = cache.read().expect("read lock");
        assert!(read.is_empty(), "cache should be empty after clear");
    }
}
