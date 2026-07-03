//! Storage connection pool — caches `Storage` instances per database path.
//!
//! Each `Storage::open()` call runs PRAGMAs and the full migration. This pool
//! ensures the connection is opened and migrated only once per `db_path`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::Storage;

/// A pool of `Storage` connections keyed by database path.
pub struct StoragePool {
    connections: Mutex<HashMap<String, Arc<Mutex<Storage>>>>,
}

impl StoragePool {
    /// Create a new empty pool.
    pub fn new() -> Self {
        Self {
            connections: Mutex::new(HashMap::new()),
        }
    }

    /// Get a cached `Storage` for the given `db_path`, or open a new one.
    ///
    /// The returned `Arc<Mutex<Storage>>` can be shared across threads.
    /// If the connection was already opened, the cached instance is returned
    /// without re-running migrations.
    pub fn get(&self, db_path: &str) -> anyhow::Result<Arc<Mutex<Storage>>> {
        let mut map = self.connections.lock().unwrap();
        if let Some(storage) = map.get(db_path) {
            return Ok(storage.clone());
        }
        let storage = Arc::new(Mutex::new(Storage::open(db_path)?));
        map.insert(db_path.to_string(), storage.clone());
        Ok(storage)
    }
}

impl Default for StoragePool {
    fn default() -> Self {
        Self::new()
    }
}

/// Global storage pool singleton.
static GLOBAL_POOL: OnceLock<StoragePool> = OnceLock::new();

/// Get the global `StoragePool` instance.
pub fn global_pool() -> &'static StoragePool {
    GLOBAL_POOL.get_or_init(StoragePool::new)
}

/// Convenience: get a cached `Storage` connection from the global pool.
///
/// This is the preferred way to obtain a `Storage` connection in tool handlers.
/// It avoids re-opening and re-migrating the database on every call.
pub fn get_storage(db_path: &str) -> anyhow::Result<Arc<Mutex<Storage>>> {
    global_pool().get(db_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pool_returns_same_instance_for_same_path() {
        let pool = StoragePool::new();
        let path = ":memory:";
        let s1 = pool.get(path).unwrap();
        let s2 = pool.get(path).unwrap();
        // Same Arc (cached)
        assert!(Arc::ptr_eq(&s1, &s2));
    }

    #[test]
    fn test_pool_returns_different_instances_for_different_paths() {
        let pool = StoragePool::new();
        let s1 = pool.get(":memory:").unwrap();
        // Use a different in-memory DB
        let s2 = pool.get("file::memory:?cache=shared").unwrap();
        // Different Arc (different path)
        assert!(!Arc::ptr_eq(&s1, &s2));
    }

    #[test]
    fn test_global_pool_is_singleton() {
        let p1 = global_pool();
        let p2 = global_pool();
        // Same static reference
        assert!(std::ptr::addr_eq(p1, p2));
    }
}
