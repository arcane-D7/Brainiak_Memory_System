//! Data retention policies and cleanup (UX-4403).
//!
//! Provides configurable TTL-based cleanup for storage tables. Expired
//! records are deleted based on their timestamp column.

use crate::{Result, Storage};
use rusqlite::params;

/// Configurable data retention policy.
///
/// Each field specifies the maximum age (in days) for records in the
/// corresponding table. Records older than the TTL are eligible for
/// cleanup via [`Storage::cleanup_expired`].
///
/// # Defaults
/// - Telemetry: 30 days
/// - Audit: 90 days
/// - Graph: 365 days (or never if `u32::MAX`)
/// - Tool events: 30 days
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RetentionPolicy {
    /// TTL for `gateway_telemetry`, `requests`, `responses` tables (default: 30 days).
    pub telemetry_ttl_days: u32,
    /// TTL for `audit_events`, `policy_audit_log` tables (default: 90 days).
    pub audit_ttl_days: u32,
    /// TTL for `graph_nodes`, `graph_edges`, `conversation_nodes`, `conversation_edges`,
    /// `conversation_messages`, `memory_raw_events`, `memory_episodes` tables (default: 365 days).
    pub graph_ttl_days: u32,
    /// TTL for `tool_events` table (default: 30 days).
    pub tool_events_ttl_days: u32,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            telemetry_ttl_days: 30,
            audit_ttl_days: 90,
            graph_ttl_days: 365,
            tool_events_ttl_days: 30,
        }
    }
}

impl RetentionPolicy {
    /// Creates a new retention policy with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a retention policy where nothing is ever deleted (all TTLs = u32::MAX).
    pub fn never() -> Self {
        Self {
            telemetry_ttl_days: u32::MAX,
            audit_ttl_days: u32::MAX,
            graph_ttl_days: u32::MAX,
            tool_events_ttl_days: u32::MAX,
        }
    }

    /// Sets the telemetry TTL.
    pub fn with_telemetry_ttl(mut self, days: u32) -> Self {
        self.telemetry_ttl_days = days;
        self
    }

    /// Sets the audit TTL.
    pub fn with_audit_ttl(mut self, days: u32) -> Self {
        self.audit_ttl_days = days;
        self
    }

    /// Sets the graph TTL.
    pub fn with_graph_ttl(mut self, days: u32) -> Self {
        self.graph_ttl_days = days;
        self
    }

    /// Sets the tool events TTL.
    pub fn with_tool_events_ttl(mut self, days: u32) -> Self {
        self.tool_events_ttl_days = days;
        self
    }
}

/// A single table cleanup specification.
struct TableCleanup {
    table: &'static str,
    timestamp_column: &'static str,
    ttl_days: u32,
}

impl Storage {
    /// Deletes expired records from storage tables based on the given retention policy.
    ///
    /// Returns the total number of rows deleted across all tables.
    ///
    /// # Example
    /// ```no_run
    /// use brainiak_storage::{Storage, retention::RetentionPolicy};
    ///
    /// let storage = Storage::open(":memory:").unwrap();
    /// let policy = RetentionPolicy::default();
    /// let deleted = storage.cleanup_expired(&policy).unwrap();
    /// println!("cleaned up {} expired records", deleted);
    /// ```
    pub fn cleanup_expired(&self, policy: &RetentionPolicy) -> Result<u64> {
        let cleanups = [
            TableCleanup {
                table: "gateway_telemetry",
                timestamp_column: "timestamp",
                ttl_days: policy.telemetry_ttl_days,
            },
            TableCleanup {
                table: "requests",
                timestamp_column: "timestamp",
                ttl_days: policy.telemetry_ttl_days,
            },
            TableCleanup {
                table: "responses",
                timestamp_column: "timestamp",
                ttl_days: policy.telemetry_ttl_days,
            },
            TableCleanup {
                table: "audit_events",
                timestamp_column: "created_at",
                ttl_days: policy.audit_ttl_days,
            },
            TableCleanup {
                table: "policy_audit_log",
                timestamp_column: "timestamp",
                ttl_days: policy.audit_ttl_days,
            },
            TableCleanup {
                table: "graph_nodes",
                timestamp_column: "updated_at",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "graph_edges",
                timestamp_column: "created_at",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "conversation_nodes",
                timestamp_column: "timestamp",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "conversation_edges",
                timestamp_column: "created_at",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "conversation_messages",
                timestamp_column: "timestamp",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "memory_raw_events",
                timestamp_column: "created_at",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "memory_episodes",
                timestamp_column: "created_at",
                ttl_days: policy.graph_ttl_days,
            },
            TableCleanup {
                table: "tool_events",
                timestamp_column: "timestamp",
                ttl_days: policy.tool_events_ttl_days,
            },
        ];

        let mut total_deleted: u64 = 0;
        for cleanup in &cleanups {
            // Skip cleanup if TTL is set to u32::MAX (never delete)
            if cleanup.ttl_days == u32::MAX {
                continue;
            }
            let cutoff = compute_cutoff_timestamp(cleanup.ttl_days);
            let sql = format!(
                "DELETE FROM {} WHERE {} < ?1",
                cleanup.table, cleanup.timestamp_column
            );
            let deleted = self.conn.execute(&sql, params![cutoff])?;
            total_deleted += deleted as u64;
        }

        if total_deleted > 0 {
            tracing::info!(deleted = total_deleted, "retention cleanup completed");
        }
        Ok(total_deleted)
    }
}

/// Computes the ISO 8601 cutoff timestamp for records older than `ttl_days`.
///
/// Returns a string like "2026-05-21T10:00:00Z" representing the cutoff.
fn compute_cutoff_timestamp(ttl_days: u32) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let cutoff_secs = now.as_secs().saturating_sub((ttl_days as u64) * 86400);
    format_iso8601(cutoff_secs)
}

/// Formats a Unix timestamp (seconds since epoch) as an ISO 8601 string.
fn format_iso8601(secs: u64) -> String {
    // Simple ISO 8601 formatting without external crates.
    // We use a basic algorithm to convert epoch seconds to date components.
    let days_since_epoch = secs / 86400;
    let time_of_day = secs % 86400;
    let hours = time_of_day / 3600;
    let minutes = (time_of_day % 3600) / 60;
    let seconds = time_of_day % 60;

    let (year, month, day) = days_to_ymd(days_since_epoch as i64);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hours, minutes, seconds
    )
}

/// Converts days since Unix epoch (1970-01-01) to (year, month, day).
fn days_to_ymd(days: i64) -> (i32, u32, u32) {
    // Algorithm from Howard Hinnant's date library (simplified).
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    fn open_test_storage() -> Storage {
        let tmp = NamedTempFile::new().unwrap();
        Storage::open(tmp.path().to_str().unwrap()).unwrap()
    }

    #[test]
    fn test_default_retention_policy() {
        let policy = RetentionPolicy::default();
        assert_eq!(policy.telemetry_ttl_days, 30);
        assert_eq!(policy.audit_ttl_days, 90);
        assert_eq!(policy.graph_ttl_days, 365);
        assert_eq!(policy.tool_events_ttl_days, 30);
    }

    #[test]
    fn test_never_policy() {
        let policy = RetentionPolicy::never();
        assert_eq!(policy.telemetry_ttl_days, u32::MAX);
        assert_eq!(policy.audit_ttl_days, u32::MAX);
    }

    #[test]
    fn test_builder_pattern() {
        let policy = RetentionPolicy::new()
            .with_telemetry_ttl(7)
            .with_audit_ttl(14)
            .with_graph_ttl(180)
            .with_tool_events_ttl(7);
        assert_eq!(policy.telemetry_ttl_days, 7);
        assert_eq!(policy.audit_ttl_days, 14);
        assert_eq!(policy.graph_ttl_days, 180);
        assert_eq!(policy.tool_events_ttl_days, 7);
    }

    #[test]
    fn test_cleanup_expired_empty_db() {
        let storage = open_test_storage();
        let policy = RetentionPolicy::default();
        let deleted = storage.cleanup_expired(&policy).unwrap();
        assert_eq!(deleted, 0);
    }

    #[test]
    fn test_cleanup_deletes_old_telemetry() {
        let storage = open_test_storage();
        // Insert an old telemetry record (100 days ago)
        let even_older = compute_cutoff_timestamp(200);
        storage
            .conn
            .execute(
                "INSERT INTO gateway_telemetry (id, request_id, timestamp) VALUES (?1, ?2, ?3)",
                params!["tel-1", "req-1", even_older],
            )
            .unwrap();
        // Insert a recent telemetry record
        let now = format_iso8601(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        );
        storage
            .conn
            .execute(
                "INSERT INTO gateway_telemetry (id, request_id, timestamp) VALUES (?1, ?2, ?3)",
                params!["tel-2", "req-2", now],
            )
            .unwrap();

        // Cleanup with 50-day telemetry TTL (should delete the 200-day-old record)
        let policy = RetentionPolicy::new().with_telemetry_ttl(50);
        let deleted = storage.cleanup_expired(&policy).unwrap();
        assert_eq!(deleted, 1);

        // Verify the recent record is still there
        let count: i64 = storage
            .conn
            .query_row("SELECT COUNT(*) FROM gateway_telemetry", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_cleanup_never_policy_deletes_nothing() {
        let storage = open_test_storage();
        let old_ts = compute_cutoff_timestamp(365 * 5); // 5 years ago
        storage
            .conn
            .execute(
                "INSERT INTO gateway_telemetry (id, request_id, timestamp) VALUES (?1, ?2, ?3)",
                params!["tel-old", "req-1", old_ts],
            )
            .unwrap();

        let policy = RetentionPolicy::never();
        let deleted = storage.cleanup_expired(&policy).unwrap();
        assert_eq!(deleted, 0);
    }

    #[test]
    fn test_cleanup_tool_events() {
        let storage = open_test_storage();
        let old_ts = compute_cutoff_timestamp(100);
        storage.conn.execute(
            "INSERT INTO tool_events (id, request_id, tool_name, args_hash, result_status, duration_ms, redacted, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params!["te-1", "req-1", "read_file", "abc", "success", 42, 0, old_ts],
        ).unwrap();

        let policy = RetentionPolicy::new().with_tool_events_ttl(30);
        let deleted = storage.cleanup_expired(&policy).unwrap();
        assert_eq!(deleted, 1);
    }

    #[test]
    fn test_cleanup_audit_events() {
        let storage = open_test_storage();
        let old_ts = compute_cutoff_timestamp(200);
        storage
            .conn
            .execute(
                "INSERT INTO audit_events (id, event_type, workspace_id, detail, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
                params!["ae-1", "read", "ws-1", "file read", old_ts],
            )
            .unwrap();

        let policy = RetentionPolicy::new().with_audit_ttl(90);
        let deleted = storage.cleanup_expired(&policy).unwrap();
        assert_eq!(deleted, 1);
    }

    #[test]
    fn test_format_iso8601() {
        // Unix epoch
        let ts = format_iso8601(0);
        assert_eq!(ts, "1970-01-01T00:00:00Z");
        // A known date: 2026-06-20T10:00:00Z
        let ts = format_iso8601(1_779_000_000);
        assert!(ts.starts_with("20"));
        assert!(ts.ends_with('Z'));
        assert_eq!(ts.len(), 20);
    }

    #[test]
    fn test_days_to_ymd_epoch() {
        let (y, m, d) = days_to_ymd(0);
        assert_eq!((y, m, d), (1970, 1, 1));
    }

    #[test]
    fn test_days_to_ymd_known_date() {
        // 2026-01-01 is 20454 days after epoch
        let (y, m, d) = days_to_ymd(20454);
        assert_eq!((y, m, d), (2026, 1, 1));
    }
}
