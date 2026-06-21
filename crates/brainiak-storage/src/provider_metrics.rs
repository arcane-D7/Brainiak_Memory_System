//! Per-provider metrics storage (UX-4401).

use crate::{Result, Storage, StoredProviderMetric};
use rusqlite::params;

impl Storage {
    pub fn upsert_provider_metric(&self, row: &StoredProviderMetric) -> Result<()> {
        self.conn.execute(
            "INSERT INTO provider_metrics (id, provider_id, p50_latency_ms, p95_latency_ms, error_rate, rate_limit_count, total_requests, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               provider_id=excluded.provider_id,
               p50_latency_ms=excluded.p50_latency_ms,
               p95_latency_ms=excluded.p95_latency_ms,
               error_rate=excluded.error_rate,
               rate_limit_count=excluded.rate_limit_count,
               total_requests=excluded.total_requests,
               updated_at=excluded.updated_at",
            params![
                row.id,
                row.provider_id,
                row.p50_latency_ms,
                row.p95_latency_ms,
                row.error_rate,
                row.rate_limit_count,
                row.total_requests,
                row.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_provider_metric(&self, provider_id: &str) -> Result<Option<StoredProviderMetric>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, provider_id, p50_latency_ms, p95_latency_ms, error_rate, rate_limit_count, total_requests, updated_at
             FROM provider_metrics WHERE provider_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![provider_id], |row| {
            Ok(StoredProviderMetric {
                id: row.get(0)?,
                provider_id: row.get(1)?,
                p50_latency_ms: row.get::<_, i64>(2)? as u64,
                p95_latency_ms: row.get::<_, i64>(3)? as u64,
                error_rate: row.get(4)?,
                rate_limit_count: row.get::<_, i64>(5)? as u32,
                total_requests: row.get::<_, i64>(6)? as u32,
                updated_at: row.get(7)?,
            })
        })?;
        if let Some(row) = rows.next() {
            Ok(Some(row?))
        } else {
            Ok(None)
        }
    }

    pub fn list_provider_metrics(&self) -> Result<Vec<StoredProviderMetric>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, provider_id, p50_latency_ms, p95_latency_ms, error_rate, rate_limit_count, total_requests, updated_at
             FROM provider_metrics ORDER BY provider_id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(StoredProviderMetric {
                id: row.get(0)?,
                provider_id: row.get(1)?,
                p50_latency_ms: row.get::<_, i64>(2)? as u64,
                p95_latency_ms: row.get::<_, i64>(3)? as u64,
                error_rate: row.get(4)?,
                rate_limit_count: row.get::<_, i64>(5)? as u32,
                total_requests: row.get::<_, i64>(6)? as u32,
                updated_at: row.get(7)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}
