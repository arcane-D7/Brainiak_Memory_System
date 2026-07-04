//! In-memory index cache with filesystem watcher invalidation.
//!
//! Caches [`IndexOutput`] per workspace to avoid reloading from disk
//! on every tool call. Provides [`get_or_load_index`] for transparent
//! cache usage and [`invalidate_index`] / [`clear_index_cache`] for
//! manual eviction.

use brainiak_core::ToolError;
use brainiak_indexer::IndexOutput;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// Global index cache: workspace_id → IndexOutput.
static INDEX_CACHE: OnceLock<RwLock<HashMap<String, Arc<IndexOutput>>>> = OnceLock::new();

/// Get the global index cache (initialized once).
fn index_cache() -> &'static RwLock<HashMap<String, Arc<IndexOutput>>> {
    INDEX_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Load or build the [`IndexOutput`] for a workspace (inner helper, no caching).
///
/// Tries to read a cached index from `{base_dir}/workspaces/{workspace_id}/index.json`.
/// If not found, attempts to auto-build from workspace roots via the indexer.
/// Falls back to [`IndexOutput::default()`] on any error.
fn load_or_build_index(base_dir: &str, workspace_id: &str) -> IndexOutput {
    let path = std::path::Path::new(base_dir)
        .join("workspaces")
        .join(workspace_id)
        .join("index.json");

    // Try loading cached index first
    if let Some(index) = std::fs::read_to_string(&path).ok().and_then(|s| {
        let v: serde_json::Value = serde_json::from_str(&s).ok()?;
        serde_json::from_value(v["index"].clone()).ok()
    }) {
        return index;
    }

    // Index not found — try to auto-build from workspace roots
    let db_path = std::path::Path::new(base_dir).join("auth.db");
    if let Ok(storage) = brainiak_storage::Storage::open(&db_path.to_string_lossy())
        && let Ok(Some(ws)) = storage.get_workspace(workspace_id)
        && !ws.roots.is_empty()
    {
        let cache_path = std::path::Path::new(base_dir)
            .join("workspaces")
            .join(workspace_id)
            .join("file_hashes.json");
        let opts = brainiak_indexer::IndexOptions {
            cache_path: Some(cache_path),
            brainiak_ignore: true,
        };
        if let Ok(index) = brainiak_indexer::build_index_with_options(&ws.roots, &opts) {
            // Save index for future calls
            let parent = path.parent().unwrap_or(std::path::Path::new("."));
            let _ = std::fs::create_dir_all(parent);
            let save = serde_json::json!({ "index": index });
            if let Ok(json) = serde_json::to_vec_pretty(&save) {
                let _ = std::fs::write(&path, json);
            }
            return index;
        }
    }

    // Fallback: return empty index
    IndexOutput::default()
}

/// Get a cached index for a workspace, loading/building it if not cached.
///
/// The returned `Arc` may be shared across callers — clone it for cheap
/// ownership transfer.
pub fn get_or_load_index(
    base_dir: &str,
    workspace_id: &str,
) -> Result<Arc<IndexOutput>, ToolError> {
    let cache = index_cache();

    // Try read lock first (fast path)
    {
        let read = cache
            .read()
            .map_err(|e| ToolError::Internal(e.to_string()))?;
        if let Some(index) = read.get(workspace_id) {
            return Ok(index.clone());
        }
    }

    // Load from disk or build (slow path)
    let index = Arc::new(load_or_build_index(base_dir, workspace_id));

    // Write to cache
    {
        let mut write = cache
            .write()
            .map_err(|e| ToolError::Internal(e.to_string()))?;
        write.insert(workspace_id.to_string(), index.clone());
    }

    Ok(index)
}

/// Invalidate (remove) the cached index for a specific workspace.
///
/// The next call to [`get_or_load_index`] for this workspace will reload it.
pub fn invalidate_index(workspace_id: &str) {
    let cache = index_cache();
    if let Ok(mut write) = cache.write() {
        write.remove(workspace_id);
    }
}

/// Clear all cached indexes.
pub fn clear_index_cache() {
    let cache = index_cache();
    if let Ok(mut write) = cache.write() {
        write.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: use a unique workspace prefix per test to avoid cross-test
    /// interference on the global cache.
    fn test_key(name: &str) -> String {
        let pid = std::process::id();
        format!("ut_{pid}_{name}")
    }

    #[test]
    fn test_index_cache_get_or_load_returns_same_arc() {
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
        let ws = test_key("clear");
        let base = ".";

        get_or_load_index(base, &ws).expect("first load should succeed");
        clear_index_cache();
        let cache = index_cache();
        let read = cache.read().expect("read lock");
        assert!(read.is_empty(), "cache should be empty after clear");
    }
}
