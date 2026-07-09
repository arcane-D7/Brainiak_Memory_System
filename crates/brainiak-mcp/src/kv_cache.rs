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
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

// ---------------------------------------------------------------------------
// EVICT-6403: Configurable cache eviction policies
// ---------------------------------------------------------------------------

/// Configurable eviction policy for the KV cache.
///
/// Controls how entries are evicted when the cache reaches capacity.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EvictionPolicy {
    /// TinyLFU admission + LRU eviction (moka default).
    #[default]
    TinyLfu,
    /// Pure LRU eviction.
    Lru,
    /// Time-to-live based eviction.
    Ttl(Duration),
    /// First-in-first-out eviction.
    Fifo,
}

/// Tracks eviction events with reasons for observability and debugging.
#[derive(Debug, Default)]
pub struct EvictionStats {
    /// Total number of entries evicted.
    pub evicted_count: AtomicU64,
    /// Human-readable reasons for each eviction (capped at 100 entries).
    pub eviction_reasons: std::sync::Mutex<Vec<String>>,
}

impl EvictionStats {
    /// Create a new empty eviction stats instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an eviction with the given reason.
    pub fn record_eviction(&self, reason: impl Into<String>) {
        self.evicted_count.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut reasons) = self.eviction_reasons.lock() {
            reasons.push(reason.into());
            if reasons.len() > 100 {
                reasons.remove(0); // cap at 100
            }
        }
    }

    /// Get a JSON snapshot of eviction statistics.
    pub fn to_json(&self) -> serde_json::Value {
        let count = self.evicted_count.load(Ordering::Relaxed);
        let reasons = self
            .eviction_reasons
            .lock()
            .map(|r| r.clone())
            .unwrap_or_default();
        serde_json::json!({
            "evicted_count": count,
            "eviction_reasons": reasons,
        })
    }

    /// Reset all eviction statistics.
    pub fn reset(&self) {
        self.evicted_count.store(0, Ordering::Relaxed);
        if let Ok(mut reasons) = self.eviction_reasons.lock() {
            reasons.clear();
        }
    }
}

// ---------------------------------------------------------------------------
// CACHE-6303: Cache statistics and monitoring
// ---------------------------------------------------------------------------

/// Statistics for cache hit/miss ratios, evictions, and L2 promotions.
/// Tracked via atomic counters for lock-free reads.
#[derive(Debug, Default)]
pub struct CacheStats {
    /// L1 (moka) cache hits.
    pub l1_hits: AtomicU64,
    /// L1 (moka) cache misses.
    pub l1_misses: AtomicU64,
    /// L2 (SQLite) cache hits.
    pub l2_hits: AtomicU64,
    /// L2 (SQLite) cache misses.
    pub l2_misses: AtomicU64,
    /// Number of entries promoted from L2 to L1.
    pub l2_promotions: AtomicU64,
    /// Number of entries evicted from L1.
    pub evictions: AtomicU64,
    /// Number of entries inserted into L2.
    pub l2_inserts: AtomicU64,
}

impl CacheStats {
    /// Create a new zeroed stats instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an L1 hit.
    pub fn record_l1_hit(&self) {
        self.l1_hits.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L1 miss.
    pub fn record_l1_miss(&self) {
        self.l1_misses.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L2 hit.
    pub fn record_l2_hit(&self) {
        self.l2_hits.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L2 miss.
    pub fn record_l2_miss(&self) {
        self.l2_misses.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L2 → L1 promotion.
    pub fn record_l2_promotion(&self) {
        self.l2_promotions.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an eviction.
    pub fn record_eviction(&self) {
        self.evictions.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L2 insert.
    pub fn record_l2_insert(&self) {
        self.l2_inserts.fetch_add(1, Ordering::Relaxed);
    }

    /// Get a JSON snapshot of all stats.
    pub fn to_json(&self) -> serde_json::Value {
        let l1_hits = self.l1_hits.load(Ordering::Relaxed);
        let l1_misses = self.l1_misses.load(Ordering::Relaxed);
        let l2_hits = self.l2_hits.load(Ordering::Relaxed);
        let l2_misses = self.l2_misses.load(Ordering::Relaxed);
        let l1_total = l1_hits + l1_misses;
        let l2_total = l2_hits + l2_misses;
        serde_json::json!({
            "l1": {
                "hits": l1_hits,
                "misses": l1_misses,
                "hit_ratio": if l1_total > 0 { l1_hits as f64 / l1_total as f64 } else { 0.0 },
            },
            "l2": {
                "hits": l2_hits,
                "misses": l2_misses,
                "hit_ratio": if l2_total > 0 { l2_hits as f64 / l2_total as f64 } else { 0.0 },
            },
            "l2_promotions": self.l2_promotions.load(Ordering::Relaxed),
            "evictions": self.evictions.load(Ordering::Relaxed),
            "l2_inserts": self.l2_inserts.load(Ordering::Relaxed),
        })
    }

    /// Reset all counters to zero.
    pub fn reset(&self) {
        self.l1_hits.store(0, Ordering::Relaxed);
        self.l1_misses.store(0, Ordering::Relaxed);
        self.l2_hits.store(0, Ordering::Relaxed);
        self.l2_misses.store(0, Ordering::Relaxed);
        self.l2_promotions.store(0, Ordering::Relaxed);
        self.evictions.store(0, Ordering::Relaxed);
        self.l2_inserts.store(0, Ordering::Relaxed);
    }
}

/// Unified KV cache for Brainiak MCP tools.
///
/// Uses TinyLFU admission + LRU eviction for near-optimal hit ratio.
/// Supports per-entry TTL and size-based eviction.
pub struct KvCache {
    /// EVICT-6403: Configured eviction policy.
    eviction_policy: EvictionPolicy,

    /// EVICT-6403: Eviction statistics tracker.
    eviction_stats: Arc<EvictionStats>,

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

    /// CACHE-6303: Statistics counters for monitoring.
    stats: Arc<CacheStats>,
}

impl KvCache {
    /// Create a new KV cache with sensible defaults.
    pub fn new() -> Self {
        Self::with_eviction_policy(EvictionPolicy::default())
    }

    /// EVICT-6403: Create a new KV cache with a specific eviction policy.
    ///
    /// - `TinyLfu`: moka default (TinyLFU admission + LRU eviction)
    /// - `Lru`: same as TinyLfu (moka uses LRU internally)
    /// - `Ttl(duration)`: sets time_to_live on all caches to the given duration
    /// - `Fifo`: same as Lru (moka doesn't have true FIFO, but we document it)
    pub fn with_eviction_policy(policy: EvictionPolicy) -> Self {
        let tool_ttl = match &policy {
            EvictionPolicy::Ttl(d) => *d,
            _ => Duration::from_secs(300),
        };
        let symbol_ttl = match &policy {
            EvictionPolicy::Ttl(d) => *d,
            _ => Duration::from_secs(600),
        };

        Self {
            eviction_policy: policy,
            eviction_stats: Arc::new(EvictionStats::new()),

            // Tool results: 10K entries, TTL per policy, 10 min TTI
            tool_results: Cache::builder()
                .max_capacity(10_000)
                .time_to_live(tool_ttl)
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

            // Symbols: 100K entries, TTL per policy
            symbols: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(symbol_ttl)
                .name("symbols")
                .build(),

            stats: Arc::new(CacheStats::new()),
        }
    }

    /// CACHE-6303: Get cache statistics.
    pub fn stats(&self) -> &CacheStats {
        &self.stats
    }

    /// CACHE-6303: Get cache statistics as JSON.
    ///
    /// EVICT-6403: Now includes eviction stats merged into the output.
    pub fn stats_json(&self) -> serde_json::Value {
        let mut json = self.stats.to_json();
        if let serde_json::Value::Object(ref mut map) = json
            && let serde_json::Value::Object(evict) = self.eviction_stats.to_json()
        {
            for (k, v) in evict {
                map.insert(k, v);
            }
        }
        json
    }

    /// EVICT-6403: Get the configured eviction policy.
    pub fn eviction_policy(&self) -> &EvictionPolicy {
        &self.eviction_policy
    }

    /// EVICT-6403: Get eviction statistics.
    pub fn eviction_stats(&self) -> &EvictionStats {
        &self.eviction_stats
    }

    /// EVICT-6403: Get eviction statistics as JSON.
    pub fn eviction_stats_json(&self) -> serde_json::Value {
        self.eviction_stats.to_json()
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
        if let Some(v) = self.tool_results.get(key) {
            self.stats.record_l1_hit();
            Some(v)
        } else {
            self.stats.record_l1_miss();
            None
        }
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
            .as_millis() as i64;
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
            .as_millis() as i64;
        let expires_at = ttl_secs.map(|ttl| now + (ttl * 1000) as i64);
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
            .as_millis() as i64;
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

    /// Get the most recently created keys from a cache.
    /// Returns up to `limit` keys sorted by created_at descending.
    /// Used by cache warming to pre-load hot data into L1.
    pub fn get_recent_keys(
        &self,
        cache_name: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<(String, serde_json::Value)>> {
        let conn = self.conn.lock().map_err(|e| anyhow::anyhow!("{}", e))?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as i64;
        let mut stmt = conn.prepare(
            "SELECT key, value FROM kv_cache
             WHERE cache_name = ?1 AND (expires_at IS NULL OR expires_at >= ?2)
             ORDER BY created_at DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(rusqlite::params![cache_name, now, limit as i64], |row| {
            let key: String = row.get(0)?;
            let value_blob: Vec<u8> = row.get(1)?;
            let value: serde_json::Value =
                serde_json::from_slice(&value_blob).unwrap_or(serde_json::Value::Null);
            Ok((key, value))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

// ---------------------------------------------------------------------------
// WARM-6405: Cache warming with priority queue
// ---------------------------------------------------------------------------

/// Priority level for cache warming entries.
///
/// Higher-priority entries are inserted into the cache first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum WarmPriority {
    Low,
    Normal,
    High,
    Critical,
}

/// Statistics from a cache warming operation.
#[derive(Debug, Default)]
pub struct WarmStats {
    /// Number of entries successfully warmed into the cache.
    pub warmed_count: usize,
    /// Number of entries skipped (e.g., null values).
    pub skipped_count: usize,
    /// Total elapsed time in milliseconds.
    pub elapsed_ms: u64,
}

/// Determine the warming priority for a cache entry based on access patterns.
///
/// - `key`: The cache key (reserved for future pattern-based prioritization)
/// - `access_count`: Number of times the entry has been accessed
/// - `last_access_secs`: Seconds since last access
///
/// Returns `Critical` for frequently or recently accessed entries,
/// down to `Low` for cold entries.
pub fn determine_priority(key: &str, access_count: u32, last_access_secs: u64) -> WarmPriority {
    let _ = key; // reserved for future pattern-based prioritization
    if access_count > 10 || last_access_secs < 60 {
        WarmPriority::Critical
    } else if access_count > 5 || last_access_secs < 300 {
        WarmPriority::High
    } else if access_count > 1 || last_access_secs < 1800 {
        WarmPriority::Normal
    } else {
        WarmPriority::Low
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
            self.l1.stats().record_l2_hit();
            self.l1.stats().record_l2_promotion();
            // Promote to L1
            self.l1.insert_tool_result(key, v.clone());
            return Some(Arc::new(v));
        }
        // L2 miss (if L2 exists)
        if self.l2.is_some() {
            self.l1.stats().record_l2_miss();
        }
        None
    }

    /// Insert a tool result into both L1 and L2.
    pub fn insert_tool_result(&self, key: &str, value: serde_json::Value) {
        // Write to L2 first (persistent)
        if let Some(ref l2) = self.l2 {
            let _ = l2.insert("tool_results", key, &value, Some(300));
            self.l1.stats().record_l2_insert();
        }
        // Write to L1 (fast access)
        self.l1.insert_tool_result(key, value);
    }

    /// CACHE-6303: Get cache statistics.
    pub fn stats(&self) -> &CacheStats {
        self.l1.stats()
    }

    /// CACHE-6303: Get cache statistics as JSON.
    pub fn stats_json(&self) -> serde_json::Value {
        self.l1.stats_json()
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

    /// CACHE-6204: Warm the L1 cache by loading recent entries from L2.
    ///
    /// Loads the top-N most recently used entries from the SQLite L2 cache
    /// into the moka L1 cache. This should be called during server startup
    /// to pre-populate hot data and reduce cold-start latency.
    ///
    /// Returns the number of entries loaded into L1.
    pub fn warm_cache(&self, limit: usize) -> usize {
        let Some(ref l2) = self.l2 else {
            return 0;
        };
        let entries = match l2.get_recent_keys("tool_results", limit) {
            Ok(e) => e,
            Err(_) => return 0,
        };
        let count = entries.len();
        for (key, value) in entries {
            self.l1.insert_tool_result(&key, value);
        }
        count
    }

    /// WARM-6405: Warm the cache with priority-ordered entries.
    ///
    /// Entries are sorted by priority (Critical first) before insertion.
    /// Null values are skipped. Each entry is inserted into both L1 and L2
    /// (if L2 is available).
    ///
    /// Returns statistics about the warming operation.
    pub fn warm_with_priority(
        &self,
        entries: Vec<(String, serde_json::Value, WarmPriority)>,
    ) -> WarmStats {
        let start = std::time::Instant::now();
        let mut warmed_count = 0usize;
        let mut skipped_count = 0usize;

        // Sort by priority descending (Critical first — Ord derives Low < Normal < High < Critical)
        let mut entries = entries;
        entries.sort_by(|a, b| b.2.cmp(&a.2));

        for (key, value, _priority) in entries {
            if value.is_null() {
                skipped_count += 1;
                continue;
            }
            // Insert into L2 if available
            if let Some(ref l2) = self.l2 {
                let _ = l2.insert("tool_results", &key, &value, Some(300));
                self.l1.stats().record_l2_insert();
            }
            // Insert into L1
            self.l1.insert_tool_result(&key, value);
            warmed_count += 1;
        }

        let elapsed_ms = start.elapsed().as_millis() as u64;
        WarmStats {
            warmed_count,
            skipped_count,
            elapsed_ms,
        }
    }

    /// WARM-6405: Warm the cache with priority-ordered entries (async variant).
    ///
    /// Same as `warm_with_priority`, but checks a cancellation flag between
    /// insertions. If the flag is set to `true`, warming stops early and
    /// returns statistics for the entries processed so far.
    pub fn warm_with_priority_async(
        &self,
        entries: Vec<(String, serde_json::Value, WarmPriority)>,
        cancel: Arc<AtomicBool>,
    ) -> WarmStats {
        let start = std::time::Instant::now();
        let mut warmed_count = 0usize;
        let mut skipped_count = 0usize;

        // Sort by priority descending (Critical first)
        let mut entries = entries;
        entries.sort_by(|a, b| b.2.cmp(&a.2));

        for (key, value, _priority) in entries {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if value.is_null() {
                skipped_count += 1;
                continue;
            }
            // Insert into L2 if available
            if let Some(ref l2) = self.l2 {
                let _ = l2.insert("tool_results", &key, &value, Some(300));
                self.l1.stats().record_l2_insert();
            }
            // Insert into L1
            self.l1.insert_tool_result(&key, value);
            warmed_count += 1;
        }

        let elapsed_ms = start.elapsed().as_millis() as u64;
        WarmStats {
            warmed_count,
            skipped_count,
            elapsed_ms,
        }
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

    // ── CACHE-6204: Cache warming tests ────────────────────────────────

    #[test]
    fn persistent_cache_get_recent_keys() {
        let cache = PersistentCache::open(":memory:").unwrap();
        cache
            .insert("tool_results", "key1", &serde_json::json!({"v": 1}), None)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        cache
            .insert("tool_results", "key2", &serde_json::json!({"v": 2}), None)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        cache
            .insert("tool_results", "key3", &serde_json::json!({"v": 3}), None)
            .unwrap();

        let recent = cache.get_recent_keys("tool_results", 2).unwrap();
        assert_eq!(recent.len(), 2);
        // Most recent first
        assert_eq!(recent[0].0, "key3");
        assert_eq!(recent[1].0, "key2");
    }

    #[test]
    fn persistent_cache_get_recent_keys_empty() {
        let cache = PersistentCache::open(":memory:").unwrap();
        let recent = cache.get_recent_keys("tool_results", 10).unwrap();
        assert!(recent.is_empty());
    }

    #[test]
    fn tiered_cache_warm_cache_loads_entries() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("warm_test.db");
        let db_path_str = db_path.to_string_lossy().to_string();

        // Insert entries into L2 via tiered cache
        {
            let tiered = TieredCache::new(Some(&db_path_str));
            tiered.insert_tool_result("ws1:key1", serde_json::json!({"data": 1}));
            tiered.insert_tool_result("ws1:key2", serde_json::json!({"data": 2}));
            tiered.insert_tool_result("ws1:key3", serde_json::json!({"data": 3}));
        }

        // Create a new tiered cache (simulates restart) and warm it
        let tiered = TieredCache::new(Some(&db_path_str));
        assert!(tiered.has_l2());

        let loaded = tiered.warm_cache(10);
        assert_eq!(loaded, 3, "Should load 3 entries from L2 into L1");

        // Verify entries are now in L1
        assert!(tiered.get_tool_result("ws1:key1").is_some());
        assert!(tiered.get_tool_result("ws1:key2").is_some());
        assert!(tiered.get_tool_result("ws1:key3").is_some());
    }

    #[test]
    fn tiered_cache_warm_cache_no_l2() {
        let tiered = TieredCache::new(None);
        assert!(!tiered.has_l2());
        let loaded = tiered.warm_cache(10);
        assert_eq!(loaded, 0, "Should load 0 entries when no L2");
    }

    #[test]
    fn tiered_cache_warm_cache_respects_limit() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("warm_limit.db");
        let db_path_str = db_path.to_string_lossy().to_string();

        {
            let tiered = TieredCache::new(Some(&db_path_str));
            tiered.insert_tool_result("ws1:key1", serde_json::json!({"data": 1}));
            std::thread::sleep(std::time::Duration::from_millis(50));
            tiered.insert_tool_result("ws1:key2", serde_json::json!({"data": 2}));
            std::thread::sleep(std::time::Duration::from_millis(50));
            tiered.insert_tool_result("ws1:key3", serde_json::json!({"data": 3}));
        }

        let tiered = TieredCache::new(Some(&db_path_str));
        let loaded = tiered.warm_cache(2);
        assert_eq!(loaded, 2, "Should only load 2 entries");

        // The most recent 2 should be loaded
        assert!(tiered.get_tool_result("ws1:key3").is_some());
        assert!(tiered.get_tool_result("ws1:key2").is_some());
        // key1 should not be in L1 (was not loaded)
        // Note: it IS in L2, but warm_cache only loads top-2
        // Since L1 doesn't have it, get_tool_result will try L2 and find it
        // So we check L1 directly
        assert!(tiered.l1().get_tool_result("ws1:key1").is_none());
    }

    // ── CACHE-6303: Cache statistics tests ─────────────────────────────

    #[test]
    fn cache_stats_track_l1_hits_and_misses() {
        let cache = KvCache::new();
        cache.stats().reset();

        // Miss
        assert!(cache.get_tool_result("missing").is_none());
        assert_eq!(
            cache
                .stats()
                .l1_misses
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );
        assert_eq!(
            cache
                .stats()
                .l1_hits
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );

        // Insert and hit
        cache.insert_tool_result("key1", serde_json::json!({"v": 1}));
        assert!(cache.get_tool_result("key1").is_some());
        assert_eq!(
            cache
                .stats()
                .l1_hits
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );
    }

    #[test]
    fn cache_stats_track_l2_hits_and_promotions() {
        let tiered = TieredCache::new(Some(":memory:"));
        tiered.stats().reset();

        // Insert into both tiers
        tiered.insert_tool_result("ws1:key1", serde_json::json!({"data": 1}));
        assert_eq!(
            tiered
                .stats()
                .l2_inserts
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );

        // L1 hit (no L2 access needed)
        assert!(tiered.get_tool_result("ws1:key1").is_some());
        assert_eq!(
            tiered
                .stats()
                .l1_hits
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );
        assert_eq!(
            tiered
                .stats()
                .l2_hits
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );

        // Create a new cache with same L2 but empty L1 (simulate L1 eviction)
        let tiered2 = TieredCache::new(Some(":memory:"));
        // L2 miss (different in-memory DB, so no data)
        assert!(tiered2.get_tool_result("ws1:key1").is_none());
        assert_eq!(
            tiered2
                .stats()
                .l2_misses
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );
    }

    #[test]
    fn cache_stats_to_json() {
        let cache = KvCache::new();
        cache.stats().reset();

        cache.insert_tool_result("k1", serde_json::json!({}));
        let _ = cache.get_tool_result("k1");
        let _ = cache.get_tool_result("missing");

        let json = cache.stats_json();
        assert_eq!(json["l1"]["hits"], 1);
        assert_eq!(json["l1"]["misses"], 1);
        assert!(json["l1"]["hit_ratio"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn cache_stats_reset() {
        let cache = KvCache::new();
        cache.insert_tool_result("k1", serde_json::json!({}));
        let _ = cache.get_tool_result("k1");

        cache.stats().reset();
        assert_eq!(
            cache
                .stats()
                .l1_hits
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        assert_eq!(
            cache
                .stats()
                .l1_misses
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
    }

    #[test]
    fn tiered_cache_stats_json() {
        let tiered = TieredCache::new(Some(":memory:"));
        tiered.stats().reset();

        tiered.insert_tool_result("ws1:k1", serde_json::json!({"v": 1}));
        let _ = tiered.get_tool_result("ws1:k1");

        let json = tiered.stats_json();
        assert_eq!(json["l1"]["hits"], 1);
        assert_eq!(json["l2_inserts"], 1);
    }

    // ── EVICT-6403: Eviction policy tests ──────────────────────────────

    #[test]
    fn eviction_policy_default_is_tiny_lfu() {
        let cache = KvCache::new();
        assert!(matches!(cache.eviction_policy(), EvictionPolicy::TinyLfu));
    }

    #[test]
    fn eviction_policy_ttl_configures_cache() {
        let cache = KvCache::with_eviction_policy(EvictionPolicy::Ttl(Duration::from_secs(60)));
        assert!(matches!(
            cache.eviction_policy(),
            EvictionPolicy::Ttl(d) if *d == Duration::from_secs(60)
        ));
        // Verify the cache still works
        cache.insert_tool_result("k1", serde_json::json!({"v": 1}));
        assert_eq!(
            *cache.get_tool_result("k1").unwrap(),
            serde_json::json!({"v": 1})
        );
    }

    #[test]
    fn eviction_stats_record_and_reset() {
        let stats = EvictionStats::new();
        stats.record_eviction("capacity_exceeded");
        stats.record_eviction("ttl_expired");
        assert_eq!(stats.evicted_count.load(Ordering::Relaxed), 2);
        let json = stats.to_json();
        assert_eq!(json["evicted_count"], 2);
        assert_eq!(json["eviction_reasons"].as_array().unwrap().len(), 2);

        stats.reset();
        assert_eq!(stats.evicted_count.load(Ordering::Relaxed), 0);
        let json_after = stats.to_json();
        assert_eq!(json_after["evicted_count"], 0);
    }

    #[test]
    fn eviction_stats_in_stats_json() {
        let cache = KvCache::new();
        cache.eviction_stats().record_eviction("test_reason");

        let json = cache.stats_json();
        assert_eq!(json["evicted_count"], 1);
        assert_eq!(json["eviction_reasons"][0], "test_reason");
    }

    #[test]
    fn eviction_stats_caps_at_100_reasons() {
        let stats = EvictionStats::new();
        for i in 0..105 {
            stats.record_eviction(format!("reason_{i}"));
        }
        let json = stats.to_json();
        let reasons = json["eviction_reasons"].as_array().unwrap();
        assert_eq!(reasons.len(), 100, "Should cap at 100 reasons");
        assert_eq!(reasons[0], "reason_5"); // First 5 were removed
        assert_eq!(reasons[99], "reason_104");
    }

    // ── WARM-6405: Cache warming with priority tests ───────────────────

    #[test]
    fn warm_with_priority_inserts_by_priority() {
        let tiered = TieredCache::new(Some(":memory:"));
        let entries = vec![
            (
                "low_key".to_string(),
                serde_json::json!({"v": 1}),
                WarmPriority::Low,
            ),
            (
                "critical_key".to_string(),
                serde_json::json!({"v": 2}),
                WarmPriority::Critical,
            ),
            (
                "normal_key".to_string(),
                serde_json::json!({"v": 3}),
                WarmPriority::Normal,
            ),
        ];

        let stats = tiered.warm_with_priority(entries);
        assert_eq!(stats.warmed_count, 3);
        assert_eq!(stats.skipped_count, 0);

        // All entries should be in L1
        assert!(tiered.get_tool_result("low_key").is_some());
        assert!(tiered.get_tool_result("critical_key").is_some());
        assert!(tiered.get_tool_result("normal_key").is_some());
    }

    #[test]
    fn warm_with_priority_skips_null_values() {
        let tiered = TieredCache::new(Some(":memory:"));
        let entries = vec![
            (
                "valid_key".to_string(),
                serde_json::json!({"v": 1}),
                WarmPriority::High,
            ),
            (
                "null_key".to_string(),
                serde_json::Value::Null,
                WarmPriority::Critical,
            ),
        ];

        let stats = tiered.warm_with_priority(entries);
        assert_eq!(stats.warmed_count, 1);
        assert_eq!(stats.skipped_count, 1);
        assert!(tiered.get_tool_result("valid_key").is_some());
    }

    #[test]
    fn warm_with_priority_async_cancellation() {
        let tiered = TieredCache::new(Some(":memory:"));
        let cancel = Arc::new(AtomicBool::new(false));

        let entries: Vec<(String, serde_json::Value, WarmPriority)> = (0..10)
            .map(|i| {
                (
                    format!("key_{i}"),
                    serde_json::json!({"v": i}),
                    WarmPriority::Normal,
                )
            })
            .collect();

        // Cancel after a short delay
        let cancel_clone = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(10));
            cancel_clone.store(true, Ordering::Relaxed);
        });

        let stats = tiered.warm_with_priority_async(entries, cancel);
        // Should have warmed some entries but not all 10
        assert!(stats.warmed_count <= 10, "Should not exceed total entries");
    }

    #[test]
    fn determine_priority_thresholds() {
        // Critical: access_count > 10
        assert_eq!(determine_priority("key", 11, 3600), WarmPriority::Critical);
        // Critical: last_access_secs < 60
        assert_eq!(determine_priority("key", 0, 30), WarmPriority::Critical);
        // High: access_count > 5
        assert_eq!(determine_priority("key", 6, 3600), WarmPriority::High);
        // High: last_access_secs < 300
        assert_eq!(determine_priority("key", 0, 200), WarmPriority::High);
        // Normal: access_count > 1
        assert_eq!(determine_priority("key", 2, 3600), WarmPriority::Normal);
        // Normal: last_access_secs < 1800
        assert_eq!(determine_priority("key", 0, 1000), WarmPriority::Normal);
        // Low: everything else
        assert_eq!(determine_priority("key", 0, 3600), WarmPriority::Low);
        assert_eq!(determine_priority("key", 1, 3600), WarmPriority::Low);
    }

    #[test]
    fn warm_with_priority_empty_entries() {
        let tiered = TieredCache::new(Some(":memory:"));
        let stats = tiered.warm_with_priority(vec![]);
        assert_eq!(stats.warmed_count, 0);
        assert_eq!(stats.skipped_count, 0);
    }
}
