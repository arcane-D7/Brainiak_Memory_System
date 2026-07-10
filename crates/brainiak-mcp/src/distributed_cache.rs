//! DIST-6501: Redis-backed L3 distributed cache.
//!
//! Trait-based abstraction for distributed cache backends (Redis, Memcached, etc.).
//! An in-memory implementation is provided for testing and single-process use.
//! No external Redis dependency is required — consumers can implement
//! `DistributedCacheBackend` for their specific backend.

use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Trait abstraction
// ---------------------------------------------------------------------------

/// Trait for distributed cache backends (Redis, Memcached, etc.).
///
/// Implementations must be `Send + Sync` for concurrent access from multiple
/// threads. The trait is intentionally minimal — `get`, `set`, `delete`, and
/// `name` — to keep the barrier for new backends low.
pub trait DistributedCacheBackend: Send + Sync {
    /// Retrieve a value by key. Returns `None` on miss.
    fn get(&self, key: &str) -> Option<serde_json::Value>;

    /// Store a value with an optional TTL in seconds.
    fn set(&self, key: &str, value: &serde_json::Value, ttl_secs: Option<u64>) -> Result<()>;

    /// Delete a key. Returns `Ok(())` even if the key did not exist.
    fn delete(&self, key: &str) -> Result<()>;

    /// Human-readable backend name (e.g. `"redis"`, `"memcached"`, `"in-memory"`).
    fn name(&self) -> &str;
}

// ---------------------------------------------------------------------------
// In-memory implementation
// ---------------------------------------------------------------------------

/// In-memory implementation of `DistributedCacheBackend`.
///
/// Suitable for testing and single-process deployments where a real
/// distributed backend is not available. Entries with a TTL expire
/// automatically on next `get`.
pub struct InMemoryDistributedCache {
    entries: std::sync::Mutex<HashMap<String, (serde_json::Value, Option<Instant>)>>,
}

impl InMemoryDistributedCache {
    /// Create a new empty in-memory distributed cache.
    pub fn new() -> Self {
        Self {
            entries: std::sync::Mutex::new(HashMap::new()),
        }
    }
}

impl Default for InMemoryDistributedCache {
    fn default() -> Self {
        Self::new()
    }
}

impl DistributedCacheBackend for InMemoryDistributedCache {
    fn get(&self, key: &str) -> Option<serde_json::Value> {
        let entries = self.entries.lock().ok()?;
        let (value, expires_at) = entries.get(key)?;
        // Check TTL expiration
        if let Some(exp) = expires_at
            && *exp < Instant::now()
        {
            return None; // Expired
        }
        Some(value.clone())
    }

    fn set(&self, key: &str, value: &serde_json::Value, ttl_secs: Option<u64>) -> Result<()> {
        let expires_at = ttl_secs.map(|ttl| Instant::now() + std::time::Duration::from_secs(ttl));
        let mut entries = self
            .entries
            .lock()
            .map_err(|e| anyhow::anyhow!("lock poisoned: {e}"))?;
        entries.insert(key.to_string(), (value.clone(), expires_at));
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|e| anyhow::anyhow!("lock poisoned: {e}"))?;
        entries.remove(key);
        Ok(())
    }

    fn name(&self) -> &str {
        "in-memory"
    }
}

// ---------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------

/// Statistics for the L3 distributed cache layer.
///
/// Tracked via atomic counters for lock-free reads.
#[derive(Debug, Default)]
pub struct DistributedCacheStats {
    /// Number of L3 cache hits.
    pub l3_hits: AtomicU64,
    /// Number of L3 cache misses.
    pub l3_misses: AtomicU64,
    /// Number of errors encountered when accessing the backend.
    pub l3_errors: AtomicU64,
}

impl DistributedCacheStats {
    /// Create a new zeroed stats instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an L3 hit.
    pub fn record_l3_hit(&self) {
        self.l3_hits.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L3 miss.
    pub fn record_l3_miss(&self) {
        self.l3_misses.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an L3 error.
    pub fn record_l3_error(&self) {
        self.l3_errors.fetch_add(1, Ordering::Relaxed);
    }

    /// Get a JSON snapshot of all stats.
    pub fn to_json(&self) -> serde_json::Value {
        let hits = self.l3_hits.load(Ordering::Relaxed);
        let misses = self.l3_misses.load(Ordering::Relaxed);
        let total = hits + misses;
        serde_json::json!({
            "l3_hits": hits,
            "l3_misses": misses,
            "l3_errors": self.l3_errors.load(Ordering::Relaxed),
            "hit_ratio": if total > 0 { hits as f64 / total as f64 } else { 0.0 },
        })
    }

    /// Reset all counters to zero.
    pub fn reset(&self) {
        self.l3_hits.store(0, Ordering::Relaxed);
        self.l3_misses.store(0, Ordering::Relaxed);
        self.l3_errors.store(0, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// DistributedCache wrapper
// ---------------------------------------------------------------------------

/// L3 distributed cache layer wrapping an optional backend.
///
/// When no backend is configured, the cache is disabled and all operations
/// are no-ops (returns `None` for `get`). This allows graceful degradation
/// in single-process deployments.
pub struct DistributedCache {
    backend: Option<Arc<dyn DistributedCacheBackend>>,
    stats: Arc<DistributedCacheStats>,
}

impl DistributedCache {
    /// Create a disabled distributed cache (no backend).
    pub fn new() -> Self {
        Self {
            backend: None,
            stats: Arc::new(DistributedCacheStats::new()),
        }
    }

    /// Create a distributed cache with the given backend.
    pub fn with_backend(backend: Arc<dyn DistributedCacheBackend>) -> Self {
        Self {
            backend: Some(backend),
            stats: Arc::new(DistributedCacheStats::new()),
        }
    }

    /// Check if the distributed cache is enabled (has a backend).
    pub fn is_enabled(&self) -> bool {
        self.backend.is_some()
    }

    /// Get a value from the distributed cache.
    ///
    /// Returns `None` if the cache is disabled, the key is missing, or
    /// an error occurs. Stats are updated accordingly.
    pub fn get(&self, key: &str) -> Option<serde_json::Value> {
        let backend = self.backend.as_ref()?;
        match backend.get(key) {
            Some(v) => {
                self.stats.record_l3_hit();
                Some(v)
            }
            None => {
                self.stats.record_l3_miss();
                None
            }
        }
    }

    /// Store a value in the distributed cache with an optional TTL.
    ///
    /// Returns `Ok(())` if the cache is disabled (no-op) or the write succeeds.
    pub fn set(&self, key: &str, value: &serde_json::Value, ttl_secs: Option<u64>) -> Result<()> {
        let Some(backend) = self.backend.as_ref() else {
            return Ok(()); // Disabled — no-op
        };
        match backend.set(key, value, ttl_secs) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.stats.record_l3_error();
                Err(e)
            }
        }
    }

    /// Delete a key from the distributed cache.
    ///
    /// Returns `Ok(())` if the cache is disabled (no-op) or the delete succeeds.
    pub fn delete(&self, key: &str) -> Result<()> {
        let Some(backend) = self.backend.as_ref() else {
            return Ok(()); // Disabled — no-op
        };
        match backend.delete(key) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.stats.record_l3_error();
                Err(e)
            }
        }
    }

    /// Get the backend name, or `"disabled"` if no backend is configured.
    pub fn backend_name(&self) -> &str {
        self.backend
            .as_ref()
            .map(|b| b.name())
            .unwrap_or("disabled")
    }

    /// Get a reference to the distributed cache statistics.
    pub fn stats(&self) -> &DistributedCacheStats {
        &self.stats
    }

    /// Get a JSON snapshot of the distributed cache statistics.
    pub fn stats_json(&self) -> serde_json::Value {
        let mut json = self.stats.to_json();
        if let serde_json::Value::Object(ref mut map) = json {
            map.insert(
                "backend".to_string(),
                serde_json::Value::String(self.backend_name().to_string()),
            );
            map.insert(
                "enabled".to_string(),
                serde_json::Value::Bool(self.is_enabled()),
            );
        }
        json
    }
}

impl Default for DistributedCache {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_backend_roundtrip() {
        let cache = InMemoryDistributedCache::new();
        let value = serde_json::json!({"key": "value", "num": 42});

        cache.set("test_key", &value, None).unwrap();
        let got = cache.get("test_key").unwrap();
        assert_eq!(got, value);
    }

    #[test]
    fn in_memory_backend_delete() {
        let cache = InMemoryDistributedCache::new();
        cache.set("key1", &serde_json::json!(1), None).unwrap();
        assert!(cache.get("key1").is_some());

        cache.delete("key1").unwrap();
        assert!(cache.get("key1").is_none());
    }

    #[test]
    fn in_memory_backend_ttl_expiration() {
        let cache = InMemoryDistributedCache::new();
        cache
            .set("ephemeral", &serde_json::json!("data"), Some(0))
            .unwrap();

        // TTL of 0 seconds — should be expired immediately or on next access
        // Since Instant::now() + Duration::from_secs(0) is essentially "now",
        // the entry may or may not be expired depending on timing.
        // We use a 1-second TTL and sleep to test properly.
        cache
            .set("short_lived", &serde_json::json!("temp"), Some(1))
            .unwrap();
        assert!(cache.get("short_lived").is_some());

        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert!(
            cache.get("short_lived").is_none(),
            "Should expire after TTL"
        );
    }

    #[test]
    fn distributed_cache_disabled_by_default() {
        let cache = DistributedCache::new();
        assert!(!cache.is_enabled());
        assert_eq!(cache.backend_name(), "disabled");
        assert!(cache.get("any_key").is_none());
    }

    #[test]
    fn distributed_cache_with_backend_tracks_stats() {
        let backend = Arc::new(InMemoryDistributedCache::new());
        let cache = DistributedCache::with_backend(backend);

        assert!(cache.is_enabled());
        assert_eq!(cache.backend_name(), "in-memory");

        // Miss
        assert!(cache.get("missing").is_none());
        assert_eq!(cache.stats().l3_misses.load(Ordering::Relaxed), 1);

        // Set + Hit
        cache
            .set("key1", &serde_json::json!({"v": 1}), None)
            .unwrap();
        assert!(cache.get("key1").is_some());
        assert_eq!(cache.stats().l3_hits.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn distributed_cache_stats_json_includes_backend_info() {
        let backend = Arc::new(InMemoryDistributedCache::new());
        let cache = DistributedCache::with_backend(backend);

        cache.set("k", &serde_json::json!(1), None).unwrap();
        let _ = cache.get("k");
        let _ = cache.get("miss");

        let json = cache.stats_json();
        assert_eq!(json["backend"], "in-memory");
        assert_eq!(json["enabled"], true);
        assert_eq!(json["l3_hits"], 1);
        assert_eq!(json["l3_misses"], 1);
    }

    #[test]
    fn distributed_cache_stats_reset() {
        let backend = Arc::new(InMemoryDistributedCache::new());
        let cache = DistributedCache::with_backend(backend);

        cache.set("k", &serde_json::json!(1), None).unwrap();
        let _ = cache.get("k");
        let _ = cache.get("miss");

        assert_eq!(cache.stats().l3_hits.load(Ordering::Relaxed), 1);
        assert_eq!(cache.stats().l3_misses.load(Ordering::Relaxed), 1);

        cache.stats().reset();
        assert_eq!(cache.stats().l3_hits.load(Ordering::Relaxed), 0);
        assert_eq!(cache.stats().l3_misses.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn distributed_cache_disabled_set_is_noop() {
        let cache = DistributedCache::new();
        // Should not error when disabled
        cache.set("key", &serde_json::json!(1), None).unwrap();
        cache.delete("key").unwrap();
    }
}
