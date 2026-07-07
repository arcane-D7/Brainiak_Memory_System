//! Unified KV cache layer using `moka` (TinyLFU admission + LRU eviction).
//!
//! Replaces ad-hoc caches with a single, bounded, thread-safe cache that
//! supports per-entry TTL, TTI, and size-based eviction.

use moka::sync::Cache;
use std::sync::Arc;
use std::time::Duration;

/// Unified KV cache for Brainiak MCP tools.
///
/// Uses TinyLFU admission + LRU eviction for near-optimal hit ratio.
/// Supports per-entry TTL and size-based eviction.
pub struct KvCache {
    /// General-purpose cache for tool results.
    /// Key: `"{workspace_id}:{tool_name}:{params_hash}"`
    /// Value: serialized tool response
    tool_results: Cache<String, Arc<serde_json::Value>>,

    /// File content cache (for snippet extraction, reference scanning).
    /// Key: file_path
    /// Value: file content (capped at 1 MB per entry)
    file_content: Cache<String, Arc<String>>,

    /// Symbol lookup cache.
    /// Key: `"{workspace_id}:symbol:{name_lowercase}"`
    /// Value: JSON array of `{file, line, kind}`
    symbols: Cache<String, Arc<serde_json::Value>>,
}

impl KvCache {
    /// Create a new KV cache with sensible defaults.
    pub fn new() -> Self {
        Self {
            // Tool results: 10K entries, 5 min TTL, 10 min TTI
            tool_results: Cache::builder()
                .max_capacity(10_000)
                .time_to_live(Duration::from_secs(300))
                .time_to_idle(Duration::from_secs(600))
                .name("tool_results")
                .build(),

            // File content: 5K files, 2 min TTI, 50 MB total weight
            file_content: Cache::builder()
                .max_capacity(5_000)
                .time_to_idle(Duration::from_secs(120))
                .weigher(|_key: &String, value: &Arc<String>| {
                    // Weight by string length (1 unit per 4 bytes)
                    let weight = value.len() / 4;
                    weight.try_into().unwrap_or(u32::MAX)
                })
                .max_capacity(50 * 1024 * 1024 / 4) // 50 MB in weight units
                .name("file_content")
                .build(),

            // Symbols: 100K entries, 10 min TTL
            symbols: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_secs(600))
                .name("symbols")
                .build(),
        }
    }

    /// Invalidate all caches for a workspace (called when index changes).
    ///
    /// Since moka doesn't support prefix-based invalidation directly,
    /// we iterate keys and remove matching ones individually.
    pub fn invalidate_workspace(&self, workspace_id: &str) {
        let prefix = format!("{}:", workspace_id);

        // Collect matching keys and remove them individually
        let keys_to_remove: Vec<String> = self
            .tool_results
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(k, _)| k.to_string())
            .collect();
        for key in &keys_to_remove {
            self.tool_results.invalidate(key);
        }
        self.tool_results.run_pending_tasks();

        let symbol_prefix = format!("{}:symbol:", workspace_id);
        let symbol_keys: Vec<String> = self
            .symbols
            .iter()
            .filter(|(k, _)| k.starts_with(&symbol_prefix))
            .map(|(k, _)| k.to_string())
            .collect();
        for key in &symbol_keys {
            self.symbols.invalidate(key);
        }
        self.symbols.run_pending_tasks();

        // File content cache is keyed by path, not workspace — invalidate all
        self.file_content.invalidate_all();
        self.file_content.run_pending_tasks();
    }

    // -- Tool results --

    /// Get cached tool result.
    pub fn get_tool_result(&self, key: &str) -> Option<Arc<serde_json::Value>> {
        self.tool_results.get(key)
    }

    /// Store tool result.
    pub fn insert_tool_result(&self, key: &str, value: serde_json::Value) {
        self.tool_results.insert(key.to_string(), Arc::new(value));
    }

    // -- File content --

    /// Get cached file content (for snippet extraction).
    pub fn get_file_content(&self, path: &str) -> Option<Arc<String>> {
        self.file_content.get(path)
    }

    /// Store file content (capped at 1 MB per entry).
    pub fn insert_file_content(&self, path: &str, content: String) {
        if content.len() <= 1_048_576 {
            self.file_content
                .insert(path.to_string(), Arc::new(content));
        }
    }

    // -- Symbols --

    /// Get cached symbol lookup.
    pub fn get_symbols(&self, key: &str) -> Option<Arc<serde_json::Value>> {
        self.symbols.get(key)
    }

    /// Store symbol lookup.
    pub fn insert_symbols(&self, key: &str, value: serde_json::Value) {
        self.symbols.insert(key.to_string(), Arc::new(value));
    }
}

impl Default for KvCache {
    fn default() -> Self {
        Self::new()
    }
}

// Global singleton instance
static KV_CACHE: std::sync::OnceLock<KvCache> = std::sync::OnceLock::new();

/// Get the global KV cache instance.
pub fn kv_cache() -> &'static KvCache {
    KV_CACHE.get_or_init(KvCache::new)
}

/// Read a file with caching. Falls back to direct read on cache miss.
/// Returns `None` if the file cannot be read.
pub fn read_file_cached(path: &str) -> Option<Arc<String>> {
    let cache = kv_cache();
    if let Some(content) = cache.get_file_content(path) {
        return Some(content);
    }
    let content = std::fs::read_to_string(path).ok()?;
    cache.insert_file_content(path, content.clone());
    Some(Arc::new(content))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kv_cache_tool_results_roundtrip() {
        let cache = KvCache::new();
        let key = "ws1:search_workspace:abc123";
        let value = serde_json::json!({"results": [1, 2, 3]});
        cache.insert_tool_result(key, value.clone());
        let got = cache.get_tool_result(key).unwrap();
        assert_eq!(*got, value);
    }

    #[test]
    fn kv_cache_file_content_roundtrip() {
        let cache = KvCache::new();
        let path = "/tmp/test_file.rs";
        let content = "fn main() {}".to_string();
        cache.insert_file_content(path, content.clone());
        let got = cache.get_file_content(path).unwrap();
        assert_eq!(*got, content);
    }

    #[test]
    fn kv_cache_file_content_rejects_large_files() {
        let cache = KvCache::new();
        let path = "/tmp/large_file.rs";
        let large_content = "x".repeat(2_000_000); // 2 MB > 1 MB limit
        cache.insert_file_content(path, large_content);
        assert!(
            cache.get_file_content(path).is_none(),
            "files >1MB should not be cached"
        );
    }

    #[test]
    fn kv_cache_invalidate_workspace() {
        let cache = KvCache::new();
        cache.insert_tool_result("ws1:search:abc", serde_json::json!({}));
        cache.insert_tool_result("ws2:search:xyz", serde_json::json!({}));
        cache.invalidate_workspace("ws1");
        // ws1 should be invalidated, ws2 should remain
        assert!(
            cache.get_tool_result("ws1:search:abc").is_none(),
            "ws1 entries should be invalidated"
        );
        assert!(
            cache.get_tool_result("ws2:search:xyz").is_some(),
            "ws2 entries should remain"
        );
    }

    #[test]
    fn read_file_cached_returns_content() {
        let dir = tempfile::TempDir::new().unwrap();
        let file_path = dir.path().join("test.rs");
        std::fs::write(&file_path, "fn main() {}").unwrap();
        let path_str = file_path.to_string_lossy().to_string();

        let content = read_file_cached(&path_str).unwrap();
        assert_eq!(&*content, "fn main() {}");

        // Second call should hit cache
        let content2 = read_file_cached(&path_str).unwrap();
        assert_eq!(&*content2, "fn main() {}");
    }
}
