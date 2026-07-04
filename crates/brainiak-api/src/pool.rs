//! r2d2 connection pool for brainiak-api.
//!
//! Provides a `StorageManager` that wraps `brainiak_storage::Storage` as an
//! r2d2-managed connection, so `PooledConnection` derefs to `Storage` and all
//! existing `Storage` methods work transparently.

use std::time::Duration;

use anyhow::Result;
use brainiak_storage::Storage;

/// An r2d2-managed `Storage` connection pool.
pub type DbPool = r2d2::Pool<StorageManager>;

/// r2d2 `ManageConnection` implementation for `brainiak_storage::Storage`.
///
/// Each pooled connection is an independent `Storage` instance with its own
/// SQLite connection.  Because the database uses WAL mode, multiple
/// connections can read concurrently without blocking.
pub struct StorageManager {
    db_path: String,
}

impl StorageManager {
    /// Create a new manager for the given database path.
    pub fn new(db_path: String) -> Self {
        Self { db_path }
    }

    /// The database path this manager connects to.
    pub fn db_path(&self) -> &str {
        &self.db_path
    }
}

impl r2d2::ManageConnection for StorageManager {
    type Connection = Storage;
    type Error = brainiak_storage::StorageError;

    fn connect(&self) -> std::result::Result<Self::Connection, Self::Error> {
        Storage::open(&self.db_path)
    }

    fn is_valid(&self, conn: &mut Self::Connection) -> std::result::Result<(), Self::Error> {
        // Quick health check: run a trivial query.
        let _: i64 = conn
            .query_one("SELECT 1", &[])
            .map_err(|e| brainiak_storage::StorageError::QueryFailed(e.to_string()))?;
        Ok(())
    }

    fn has_broken(&self, _conn: &mut Self::Connection) -> bool {
        false
    }
}

/// Build a connection pool for the given database path.
///
/// Defaults:
/// - Minimum idle connections: 2
/// - Maximum pool size: 8
/// - Connection timeout: 30 seconds
pub fn create_pool(db_path: &str) -> Result<DbPool> {
    let manager = StorageManager::new(db_path.to_owned());
    let pool = r2d2::Pool::builder()
        .min_idle(Some(2))
        .max_size(8)
        .connection_timeout(Duration::from_secs(30))
        .build(manager)?;
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pool_opens_storage() {
        let pool = create_pool(":memory:").unwrap();
        let storage = pool.get().unwrap();
        // PooledConnection<StorageManager> derefs to Storage
        let workspaces = storage.list_workspaces().unwrap();
        assert!(workspaces.is_empty());
    }

    #[test]
    fn test_pool_basic() {
        let pool = create_pool(":memory:").unwrap();
        let s1 = pool.get().unwrap();
        let s2 = pool.get().unwrap();
        // Each call returns a different connection from the pool
        assert!(s1.list_workspaces().is_ok());
        assert!(s2.list_workspaces().is_ok());
    }
}
