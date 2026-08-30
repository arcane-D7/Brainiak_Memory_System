use crate::{Result, Storage};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredModelBenchmarkRun {
    pub id: String,
    pub model_id: String,
    pub model_revision: String,
    pub recipe_id: String,
    pub role: String,
    pub runtime: String,
    pub provider: String,
    pub device: String,
    pub driver: Option<String>,
    pub benchmark_revision: String,
    pub corpus_id: String,
    pub corpus_revision: String,
    pub synthetic: bool,
    pub metrics_json: String,
    pub status: String,
    pub created_at: String,
}

impl Storage {
    pub fn upsert_model_benchmark_run(&self, run: &StoredModelBenchmarkRun) -> Result<()> {
        self.conn.execute(
            "INSERT INTO model_benchmark_runs(
               id, model_id, model_revision, recipe_id, role, runtime, provider, device,
               driver, benchmark_revision, corpus_id, corpus_revision, synthetic, metrics_json,
               status, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
             ON CONFLICT(id) DO UPDATE SET
               model_id=excluded.model_id,
               model_revision=excluded.model_revision,
               recipe_id=excluded.recipe_id,
               role=excluded.role,
               runtime=excluded.runtime,
               provider=excluded.provider,
               device=excluded.device,
               driver=excluded.driver,
               benchmark_revision=excluded.benchmark_revision,
               corpus_id=excluded.corpus_id,
               corpus_revision=excluded.corpus_revision,
               synthetic=excluded.synthetic,
               metrics_json=excluded.metrics_json,
               status=excluded.status,
               created_at=excluded.created_at",
            params![
                run.id,
                run.model_id,
                run.model_revision,
                run.recipe_id,
                run.role,
                run.runtime,
                run.provider,
                run.device,
                run.driver,
                run.benchmark_revision,
                run.corpus_id,
                run.corpus_revision,
                run.synthetic as i64,
                run.metrics_json,
                run.status,
                run.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_model_benchmark_runs(&self) -> Result<Vec<StoredModelBenchmarkRun>> {
        let mut statement = self.conn.prepare(
            "SELECT id, model_id, model_revision, recipe_id, role, runtime, provider, device,
                    driver, benchmark_revision, corpus_id, corpus_revision, synthetic,
                    metrics_json, status, created_at
             FROM model_benchmark_runs ORDER BY created_at DESC, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(StoredModelBenchmarkRun {
                id: row.get(0)?,
                model_id: row.get(1)?,
                model_revision: row.get(2)?,
                recipe_id: row.get(3)?,
                role: row.get(4)?,
                runtime: row.get(5)?,
                provider: row.get(6)?,
                device: row.get(7)?,
                driver: row.get(8)?,
                benchmark_revision: row.get(9)?,
                corpus_id: row.get(10)?,
                corpus_revision: row.get(11)?,
                synthetic: row.get::<_, i64>(12)? != 0,
                metrics_json: row.get(13)?,
                status: row.get(14)?,
                created_at: row.get(15)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Loads a single run by ID.
    pub fn get_model_benchmark_run(&self, id: &str) -> Result<Option<StoredModelBenchmarkRun>> {
        let mut statement = self.conn.prepare(
            "SELECT id, model_id, model_revision, recipe_id, role, runtime, provider, device,
                    driver, benchmark_revision, corpus_id, corpus_revision, synthetic,
                    metrics_json, status, created_at
             FROM model_benchmark_runs WHERE id=?1",
        )?;
        let mut rows = statement.query(params![id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        Ok(Some(StoredModelBenchmarkRun {
            id: row.get(0)?,
            model_id: row.get(1)?,
            model_revision: row.get(2)?,
            recipe_id: row.get(3)?,
            role: row.get(4)?,
            runtime: row.get(5)?,
            provider: row.get(6)?,
            device: row.get(7)?,
            driver: row.get(8)?,
            benchmark_revision: row.get(9)?,
            corpus_id: row.get(10)?,
            corpus_revision: row.get(11)?,
            synthetic: row.get::<_, i64>(12)? != 0,
            metrics_json: row.get(13)?,
            status: row.get(14)?,
            created_at: row.get(15)?,
        }))
    }

    /// Marks every run for the same model/recipe/provider/device combination
    /// except `keep_id` as superseded.
    ///
    /// Promotion is exclusive per device combination — the same recipe CAN be
    /// certified on NPU, GPU, and CPU at once (the certification matrix), but
    /// only one certified run may exist per device so a stale benchmark can
    /// never keep driving recommendations for that device.
    pub fn supersede_other_benchmark_runs(
        &self,
        model_id: &str,
        recipe_id: &str,
        provider: &str,
        device: &str,
        keep_id: &str,
    ) -> Result<usize> {
        self.conn
            .execute(
                "UPDATE model_benchmark_runs SET status='superseded'
             WHERE model_id=?1 AND recipe_id=?2 AND provider=?3 AND device=?4
               AND id<>?5 AND status NOT IN ('failed')",
                params![model_id, recipe_id, provider, device, keep_id],
            )
            .map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> StoredModelBenchmarkRun {
        StoredModelBenchmarkRun {
            id: "run-1".to_string(),
            model_id: "model".to_string(),
            model_revision: "revision".to_string(),
            recipe_id: "recipe".to_string(),
            role: "embedding".to_string(),
            runtime: "fixture".to_string(),
            provider: "fixture".to_string(),
            device: "CPU".to_string(),
            driver: None,
            benchmark_revision: "bench-1".to_string(),
            corpus_id: "corpus".to_string(),
            corpus_revision: "1".to_string(),
            synthetic: true,
            metrics_json: "{}".to_string(),
            status: "smoke_only".to_string(),
            created_at: "2026-08-29T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn benchmark_run_persists_identity_and_synthetic_status() {
        let storage = Storage::open(":memory:").unwrap();
        storage.upsert_model_benchmark_run(&run()).unwrap();
        let listed = storage.list_model_benchmark_runs().unwrap();
        assert_eq!(listed, vec![run()]);
    }

    #[test]
    fn promotion_supersedes_prior_runs_exclusively_per_device() {
        let storage = Storage::open(":memory:").unwrap();
        let mut first = run();
        first.status = "benchmarked".to_string();
        let mut same_device_newer = run();
        same_device_newer.id = "run-2".to_string();
        same_device_newer.status = "benchmarked".to_string();
        let mut other_device = run();
        other_device.id = "run-3".to_string();
        other_device.provider = "openvino_npu".to_string();
        other_device.device = "Intel AI Boost".to_string();
        other_device.status = "benchmarked".to_string();
        let mut failed = run();
        failed.id = "run-4".to_string();
        failed.status = "failed".to_string();
        storage.upsert_model_benchmark_run(&first).unwrap();
        storage
            .upsert_model_benchmark_run(&same_device_newer)
            .unwrap();
        storage.upsert_model_benchmark_run(&other_device).unwrap();
        storage.upsert_model_benchmark_run(&failed).unwrap();
        // Promoting run-2 supersedes only the same-device prior run.
        assert_eq!(
            storage
                .supersede_other_benchmark_runs("model", "recipe", "fixture", "CPU", "run-2")
                .unwrap(),
            1
        );
        assert_eq!(
            storage
                .get_model_benchmark_run("run-1")
                .unwrap()
                .unwrap()
                .status,
            "superseded"
        );
        // A different device keeps its certification — the matrix requires
        // NPU/GPU/CPU certified side by side for the same recipe.
        assert_eq!(
            storage
                .get_model_benchmark_run("run-3")
                .unwrap()
                .unwrap()
                .status,
            "benchmarked"
        );
        // Failed runs are preserved for debugging; superseding them would
        // erase failure evidence.
        assert_eq!(
            storage
                .get_model_benchmark_run("run-4")
                .unwrap()
                .unwrap()
                .status,
            "failed"
        );
    }
}
