//! Per-model benchmark storage (UX-4401).

use crate::{Result, Storage, StoredModelBenchmark};
use rusqlite::params;

impl Storage {
    pub fn upsert_model_benchmark(&self, row: &StoredModelBenchmark) -> Result<()> {
        self.conn.execute(
            "INSERT INTO model_benchmarks (id, model_id, category, score, rank, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               model_id=excluded.model_id,
               category=excluded.category,
               score=excluded.score,
               rank=excluded.rank,
               updated_at=excluded.updated_at",
            params![
                row.id,
                row.model_id,
                row.category,
                row.score,
                row.rank,
                row.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_model_benchmarks(&self) -> Result<Vec<StoredModelBenchmark>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, model_id, category, score, rank, updated_at
             FROM model_benchmarks ORDER BY rank",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(StoredModelBenchmark {
                id: row.get(0)?,
                model_id: row.get(1)?,
                category: row.get(2)?,
                score: row.get(3)?,
                rank: row.get::<_, i64>(4)? as u32,
                updated_at: row.get(5)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn list_model_benchmarks_by_category(
        &self,
        category: &str,
    ) -> Result<Vec<StoredModelBenchmark>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, model_id, category, score, rank, updated_at
             FROM model_benchmarks WHERE category = ?1 ORDER BY rank",
        )?;
        let rows = stmt.query_map(params![category], |row| {
            Ok(StoredModelBenchmark {
                id: row.get(0)?,
                model_id: row.get(1)?,
                category: row.get(2)?,
                score: row.get(3)?,
                rank: row.get::<_, i64>(4)? as u32,
                updated_at: row.get(5)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}
