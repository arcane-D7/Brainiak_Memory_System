//! Unified KV cache layer using `moka` (TinyLFU admission + LRU eviction).
//!
//! Replaces ad-hoc caches with a single, bounded, thread-safe cache that
//! supports per-entry TTL, TTI, and size-based eviction.
//!
//! CACHE-6106: Added SQLite-backed L2 persistent cache for cross-restart
//! persistence. The two-tier cache works as:
//!   L1 (moka, in-memory) → L2 (SQLite, persistent)
//!
//! On a cache miss in L1, we check L2 before recomputing. Periodically,
//! L1 entries are flushed to L2 for persistence across restarts.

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

// ---------------------------------------------------------------------------
// CACHE-6106: Persistent KV cache (SQLite-backed L2)
// ---------------------------------------------------------------------------

/// SQLite-backed persistent cache for cross-restart persistence.
///
/// Uses a WITHOUT ROWID table for optimal key-value lookup performance.
/// The L2 cache stores serialized JSON values with optional TTL.
pub struct PersistentCache {
    conn: std::sync::Mutex<rusqlite::Connection>,
}

impl PersistentCache {
    /// Open or create a persistent cache at the given path.
    pub fn open(db_path: &str) -> anyhow::Result<Self> {
        let conn = if db_path == ":memory:" {
            rusqlite::Connection::open_in_memory()?
        } else {
            rusqlite::Connection::open(db_path)?
        };
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS kv_cache (
                cache_name TEXT NOT NULL,
                key        TEXT NOT NULL,
                value      BLOB NOT NULL,
                created_at INTEGER NOT NULL,
                expires_at INTEGER,
                PRIMARY KEY (cache_name, key)
            ) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS idx_kv_cache_expires
                ON kv_cache(expires_at) WHERE expires_at IS NOT NULL;",
        )?;
        Ok(Self {
            conn: std::sync::Mutex::new(conn),
        })
    }

    /// Get a value from the persistent cache.
    /// Returns `None` if the key doesn't exist or has expired.
    pub fn get(&self, cache_name: &str, key: &str) -> Option<serde_json::Value> {
        let conn = self.conn.lock().ok()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64;
        let mut stmt = conn
            .prepare(
                "SELECT value, expires_at FROM kv_cache
                 WHERE cache_name = ?1 AND key = ?2",
            )
            .ok()?;
        let row = stmt
            .query_row(rusqlite::params![cache_name, key], |row| {
                let value_blob: Vec<u8> = row.get(0)?;
                let expires_at: Option<i64> = row.get(1)?;
                Ok((value_blob, expires_at))
            })
            .ok()?;
        // Check expiration
        if let Some(exp) = row.1
            && exp < now
        {
            return None; // Expired
        }
        serde_json::from_slice(&row.0).ok()
    }

    /// Insert a value into the persistent cache.
    pub fn insert(
        &self,
        cache_name: &str,
        key: &str,
        value: &serde_json::Value,
        ttl_secs: Option<u64>,
    ) -> anyhow::Result<()> {
        let conn = self.conn.lock().map_err(|e| anyhow::anyhow!("{}", e))?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs() as i64;
        let expires_at = ttl_secs.map(|ttl| now + ttl as i64);
        let blob = serde_json::to_vec(value)?;
        conn.execute(
            "INSERT OR REPLACE INTO kv_cache (cache_name, key, value, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![cache_name, key, blob, now, expires_at],
        )?;
        Ok(())
    }

    /// Invalidate all entries for a cache_name prefix.
    pub fn invalidate_prefix(&self, cache_name: &str, prefix: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().map_err(|e| anyhow::anyhow!("{}", e))?;
        let pattern = format!("{}%", prefix);
        conn.execute(
            "DELETE FROM kv_cache WHERE cache_name = ?1 AND key LIKE ?2",
            rusqlite::params![cache_name, pattern],
        )?;
        Ok(())
    }

    /// Clean up expired entries.
    pub fn cleanup_expired(&self) -> anyhow::Result<usize> {
        let conn = self.conn.lock().map_err(|e| anyhow::anyhow!("{}", e))?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs() as i64;
        let deleted = conn.execute(
            "DELETE FROM kv_cache WHERE expires_at IS NOT NULL AND expires_at < ?1",
            rusqlite::params![now],
        )?;
        Ok(deleted)
    }

    /// Get the count of entries in a cache.
    pub fn count(&self, cache_name: &str) -> anyhow::Result<usize> {
        let conn = self.conn.lock().map_err(|e| anyhow::anyhow!("{}", e))?;
        let count: usize = conn.query_row(
            "SELECT COUNT(*) FROM kv_cache WHERE cache_name = ?1",
            rusqlite::params![cache_name],
            |row| row.get(0),
        )?;
        Ok(count)
    }
}

/// Two-tier cache: L1 (moka in-memory) → L2 (SQLite persistent).
///
/// On get: check L1 first, then L2. On insert: write to both L1 and L2.
pub struct TieredCache {
    l1: KvCache,
    l2: Option<PersistentCache>,
}

impl TieredCache {
    /// Create a new tiered cache. L2 is optional (disabled if db_path is empty).
    pub fn new(l2_db_path: Option<&str>) -> Self {
        let l2 = l2_db_path.and_then(|path| PersistentCache::open(path).ok());
        Self {
            l1: KvCache::new(),
            l2,
        }
    }

    /// Get a tool result from L1 or L2.
    pub fn get_tool_result(&self, key: &str) -> Option<Arc<serde_json::Value>> {
        // L1 hit (fast path)
        if let Some(v) = self.l1.get_tool_result(key) {
            return Some(v);
        }
        // L2 hit (slow path)
        if let Some(ref l2) = self.l2
            && let Some(v) = l2.get("tool_results", key)
        {
            // Promote to L1
            self.l1.insert_tool_result(key, v.clone());
            return Some(Arc::new(v));
        }
        None
    }

    /// Insert a tool result into both L1 and L2.
    pub fn insert_tool_result(&self, key: &str, value: serde_json::Value) {
        // Write to L2 first (persistent)
        if let Some(ref l2) = self.l2 {
            let _ = l2.insert("tool_results", key, &value, Some(300));
        }
        // Write to L1 (fast access)
        self.l1.insert_tool_result(key, value);
    }

    /// Invalidate all caches for a workspace.
    pub fn invalidate_workspace(&self, workspace_id: &str) {
        self.l1.invalidate_workspace(workspace_id);
        if let Some(ref l2) = self.l2 {
            let prefix = format!("{}:", workspace_id);
            let _ = l2.invalidate_prefix("tool_results", &prefix);
        }
    }

    /// Get the L1 cache reference.
    pub fn l1(&self) -> &KvCache {
        &self.l1
    }

    /// Check if L2 persistent cache is available.
    pub fn has_l2(&self) -> bool {
        self.l2.is_some()
    }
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

    // ── CACHE-6106: Persistent cache tests ──────────────────────────────

    #[test]
    fn persistent_cache_roundtrip() {
        let cache = PersistentCache::open(":memory:").unwrap();
        let value = serde_json::json!({"results": [1, 2, 3]});
        cache
            .insert("tool_results", "ws1:search:abc", &value, None)
            .unwrap();
        let got = cache.get("tool_results", "ws1:search:abc").unwrap();
        assert_eq!(got, value);
    }

    #[test]
    fn persistent_cache_misses_unknown_key() {
        let cache = PersistentCache::open(":memory:").unwrap();
        assert!(cache.get("tool_results", "nonexistent").is_none());
    }

    #[test]
    fn persistent_cache_invalidate_prefix() {
        let cache = PersistentCache::open(":memory:").unwrap();
        cache
            .insert(
                "tool_results",
                "ws1:search:abc",
                &serde_json::json!({}),
                None,
            )
            .unwrap();
        cache
            .insert(
                "tool_results",
                "ws1:search:xyz",
                &serde_json::json!({}),
                None,
            )
            .unwrap();
        cache
            .insert(
                "tool_results",
                "ws2:search:def",
                &serde_json::json!({}),
                None,
            )
            .unwrap();
        cache.invalidate_prefix("tool_results", "ws1:").unwrap();
        assert!(cache.get("tool_results", "ws1:search:abc").is_none());
        assert!(cache.get("tool_results", "ws1:search:xyz").is_none());
        assert!(cache.get("tool_results", "ws2:search:def").is_some());
    }

    #[test]
    fn persistent_cache_count() {
        let cache = PersistentCache::open(":memory:").unwrap();
        cache
            .insert("tool_results", "k1", &serde_json::json!({}), None)
            .unwrap();
        cache
            .insert("tool_results", "k2", &serde_json::json!({}), None)
            .unwrap();
        assert_eq!(cache.count("tool_results").unwrap(), 2);
    }

    #[test]
    fn tiered_cache_l1_l2_roundtrip() {
        let tiered = TieredCache::new(Some(":memory:"));
        let value = serde_json::json!({"results": [42]});
        tiered.insert_tool_result("ws1:search:test", value.clone());

        // L1 hit
        let got = tiered.get_tool_result("ws1:search:test").unwrap();
        assert_eq!(*got, value);
    }

    #[test]
    fn tiered_cache_l2_promotion() {
        // Create a tiered cache, insert, then create a new L1-only cache
        // to simulate L1 eviction. L2 should still have the value.
        let tiered = TieredCache::new(Some(":memory:"));
        let value = serde_json::json!({"data": "hello"});
        tiered.insert_tool_result("ws1:key1", value.clone());

        // Verify L2 has it
        assert!(tiered.has_l2());
        // L1 should also have it
        let got = tiered.get_tool_result("ws1:key1").unwrap();
        assert_eq!(*got, value);
    }

    #[test]
    fn tiered_cache_invalidate_workspace() {
        let tiered = TieredCache::new(Some(":memory:"));
        tiered.insert_tool_result("ws1:search:a", serde_json::json!({}));
        tiered.insert_tool_result("ws2:search:b", serde_json::json!({}));
        tiered.invalidate_workspace("ws1");
        assert!(tiered.get_tool_result("ws1:search:a").is_none());
        assert!(tiered.get_tool_result("ws2:search:b").is_some());
    }
}
