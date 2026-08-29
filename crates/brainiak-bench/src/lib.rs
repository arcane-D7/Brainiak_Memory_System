use brainiak_storage::{Storage, StoredModelBenchmarkRun};
pub mod repo_corpus;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

pub const BENCHMARK_REVISION: &str = "brainiak-benchmark-2026-08-29";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkRole {
    Embedding,
    Reranker,
    Summarizer,
    StackActivation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkEnvironment {
    pub model_id: String,
    pub model_revision: String,
    pub recipe_id: String,
    pub role: BenchmarkRole,
    pub runtime: String,
    pub provider: String,
    pub device: String,
    pub driver: Option<String>,
    pub benchmark_revision: String,
    pub corpus_id: String,
    pub corpus_revision: String,
    pub synthetic: bool,
}

impl BenchmarkEnvironment {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("model_id", &self.model_id),
            ("model_revision", &self.model_revision),
            ("recipe_id", &self.recipe_id),
            ("runtime", &self.runtime),
            ("provider", &self.provider),
            ("device", &self.device),
            ("benchmark_revision", &self.benchmark_revision),
            ("corpus_id", &self.corpus_id),
            ("corpus_revision", &self.corpus_revision),
        ] {
            if value.trim().is_empty() {
                return Err(format!("benchmark environment {name} must not be empty"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LatencySummary {
    pub samples: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
}

pub fn summarize_latencies(samples: &[Duration]) -> Result<LatencySummary, String> {
    if samples.is_empty() {
        return Err("latency samples must not be empty".to_string());
    }
    let mut values = samples
        .iter()
        .map(|sample| sample.as_secs_f64() * 1000.0)
        .collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    Ok(LatencySummary {
        samples: values.len(),
        p50_ms: percentile(&values, 0.50),
        p95_ms: percentile(&values, 0.95),
    })
}

fn percentile(values: &[f64], quantile: f64) -> f64 {
    let index = ((values.len() - 1) as f64 * quantile).round() as usize;
    values[index]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ResourceMeasurements {
    pub cold_load_ms: Option<u64>,
    pub warm_load_ms: Option<u64>,
    pub unload_ms: Option<u64>,
    pub peak_rss_bytes: Option<u64>,
    pub disk_bytes: Option<u64>,
    pub power_mw: Option<u64>,
    pub compilation_cache_hit: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RetrievalQualityMetrics {
    pub recall_at_1: f64,
    pub recall_at_5: f64,
    pub recall_at_10: f64,
    pub recall_at_20: f64,
    pub mrr: f64,
    pub ndcg: f64,
    pub candidate_recall: Option<f64>,
}

pub fn retrieval_quality(
    ranked_ids: &[String],
    relevant_ids: &[String],
    candidate_ids: Option<&[String]>,
) -> RetrievalQualityMetrics {
    let relevant = relevant_ids.iter().collect::<HashSet<_>>();
    let recall = |limit: usize| {
        if relevant.is_empty() {
            return 0.0;
        }
        ranked_ids
            .iter()
            .take(limit)
            .filter(|id| relevant.contains(id))
            .collect::<HashSet<_>>()
            .len() as f64
            / relevant.len() as f64
    };
    let mrr = ranked_ids
        .iter()
        .position(|id| relevant.contains(id))
        .map(|index| 1.0 / (index + 1) as f64)
        .unwrap_or(0.0);
    let dcg = ranked_ids
        .iter()
        .enumerate()
        .filter(|(_, id)| relevant.contains(id))
        .map(|(index, _)| 1.0 / ((index + 2) as f64).log2())
        .sum::<f64>();
    let ideal_dcg = (0..relevant.len())
        .map(|index| 1.0 / ((index + 2) as f64).log2())
        .sum::<f64>();
    let candidate_recall = candidate_ids.map(|candidates| {
        if relevant.is_empty() {
            return 0.0;
        }
        candidates
            .iter()
            .filter(|id| relevant.contains(id))
            .collect::<HashSet<_>>()
            .len() as f64
            / relevant.len() as f64
    });
    RetrievalQualityMetrics {
        recall_at_1: recall(1),
        recall_at_5: recall(5),
        recall_at_10: recall(10),
        recall_at_20: recall(20),
        mrr,
        ndcg: if ideal_dcg == 0.0 {
            0.0
        } else {
            dcg / ideal_dcg
        },
        candidate_recall,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusQuery {
    pub id: String,
    pub relevant_ids: Vec<String>,
    pub candidate_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedCorpus {
    pub id: String,
    pub revision: String,
    pub source: String,
    pub synthetic: bool,
    pub queries: Vec<CorpusQuery>,
}

impl PinnedCorpus {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.revision.trim().is_empty() {
            return Err("corpus id and revision must not be empty".to_string());
        }
        if self.queries.is_empty() {
            return Err("corpus must contain at least one query".to_string());
        }
        if self.queries.iter().any(|query| {
            query.id.trim().is_empty()
                || query.relevant_ids.is_empty()
                || query.candidate_ids.is_empty()
        }) {
            return Err("corpus queries must have IDs, relevant IDs, and candidates".to_string());
        }
        Ok(())
    }

    pub fn synthetic_smoke() -> Self {
        Self {
            id: "synthetic-retrieval-smoke".to_string(),
            revision: "1".to_string(),
            source: "generated test fixtures".to_string(),
            synthetic: true,
            queries: vec![
                CorpusQuery {
                    id: "query-authentication".to_string(),
                    relevant_ids: vec!["doc-auth".to_string()],
                    candidate_ids: vec!["doc-auth".to_string(), "doc-cache".to_string()],
                },
                CorpusQuery {
                    id: "query-storage".to_string(),
                    relevant_ids: vec!["doc-storage".to_string()],
                    candidate_ids: vec!["doc-storage".to_string(), "doc-api".to_string()],
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkRecord {
    pub scenario: String,
    pub environment: BenchmarkEnvironment,
    pub latency: Option<LatencySummary>,
    pub throughput_items_per_sec: Option<f64>,
    pub resources: ResourceMeasurements,
    pub quality: Option<RetrievalQualityMetrics>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchmarkStatus {
    SmokeOnly,
    Benchmarked,
    DeviceCertified,
    ProductionRecommended,
    Failed,
    Superseded,
}

impl BenchmarkStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SmokeOnly => "smoke_only",
            Self::Benchmarked => "benchmarked",
            Self::DeviceCertified => "device_certified",
            Self::ProductionRecommended => "production_recommended",
            Self::Failed => "failed",
            Self::Superseded => "superseded",
        }
    }
}

impl BenchmarkRecord {
    pub fn validate(&self) -> Result<(), String> {
        if self.scenario.trim().is_empty() {
            return Err("benchmark scenario must not be empty".to_string());
        }
        self.environment.validate()
    }
}

pub fn persist_record(
    storage: &Storage,
    id: impl Into<String>,
    record: &BenchmarkRecord,
    status: impl Into<String>,
    created_at: impl Into<String>,
) -> Result<(), String> {
    record.validate()?;
    let status = status.into();
    validate_status(record, &status)?;
    let environment = &record.environment;
    let metrics_json = serde_json::to_string(record).map_err(|error| error.to_string())?;
    storage
        .upsert_model_benchmark_run(&StoredModelBenchmarkRun {
            id: id.into(),
            model_id: environment.model_id.clone(),
            model_revision: environment.model_revision.clone(),
            recipe_id: environment.recipe_id.clone(),
            role: serde_json::to_string(&environment.role)
                .map_err(|error| error.to_string())?
                .trim_matches('"')
                .to_string(),
            runtime: environment.runtime.clone(),
            provider: environment.provider.clone(),
            device: environment.device.clone(),
            driver: environment.driver.clone(),
            benchmark_revision: environment.benchmark_revision.clone(),
            corpus_id: environment.corpus_id.clone(),
            corpus_revision: environment.corpus_revision.clone(),
            synthetic: environment.synthetic,
            metrics_json,
            status,
            created_at: created_at.into(),
        })
        .map_err(|error| error.to_string())
}

/// Validates a benchmark status transition against the stored evidence.
/// Public so the API can re-validate before persisting a promotion.
pub fn validate_status(record: &BenchmarkRecord, status: &str) -> Result<(), String> {
    let known = [
        "smoke_only",
        "benchmarked",
        "device_certified",
        "production_recommended",
        "failed",
        "superseded",
    ];
    if !known.contains(&status) {
        return Err(format!("unknown benchmark status: {status}"));
    }
    if matches!(status, "device_certified" | "production_recommended")
        && record.environment.synthetic
    {
        return Err(format!("{status} requires non-synthetic corpus evidence"));
    }
    if status == "production_recommended"
        && (record.quality.is_none() || record.resources.peak_rss_bytes.is_none())
    {
        return Err(
            "production_recommended requires quality and peak RSS measurements".to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment() -> BenchmarkEnvironment {
        BenchmarkEnvironment {
            model_id: "model".to_string(),
            model_revision: "revision".to_string(),
            recipe_id: "recipe".to_string(),
            role: BenchmarkRole::Embedding,
            runtime: "synthetic".to_string(),
            provider: "fixture".to_string(),
            device: "CPU".to_string(),
            driver: None,
            benchmark_revision: BENCHMARK_REVISION.to_string(),
            corpus_id: "corpus".to_string(),
            corpus_revision: "1".to_string(),
            synthetic: true,
        }
    }

    #[test]
    fn quality_metrics_cover_recall_mrr_ndcg_and_candidate_recall() {
        let metrics = retrieval_quality(
            &["wrong".to_string(), "right".to_string()],
            &["right".to_string()],
            Some(&["right".to_string()]),
        );
        assert_eq!(metrics.recall_at_1, 0.0);
        assert_eq!(metrics.recall_at_5, 1.0);
        assert_eq!(metrics.mrr, 0.5);
        assert_eq!(metrics.candidate_recall, Some(1.0));
        assert!(metrics.ndcg > 0.0);
    }

    #[test]
    fn latency_summary_is_reproducible_and_rejects_empty_samples() {
        assert!(summarize_latencies(&[]).is_err());
        let summary = summarize_latencies(&[
            Duration::from_millis(10),
            Duration::from_millis(20),
            Duration::from_millis(100),
        ])
        .unwrap();
        assert_eq!(summary.samples, 3);
        assert_eq!(summary.p50_ms, 20.0);
        assert_eq!(summary.p95_ms, 100.0);
    }

    #[test]
    fn synthetic_corpus_is_distinguished_from_repository_quality_data() {
        let corpus = PinnedCorpus::synthetic_smoke();
        assert!(corpus.synthetic);
        assert_eq!(corpus.source, "generated test fixtures");
        corpus.validate().unwrap();
    }

    #[test]
    fn environment_and_record_require_identity_fields() {
        let mut invalid_environment = environment();
        invalid_environment.validate().unwrap();
        invalid_environment.provider.clear();
        assert!(invalid_environment.validate().is_err());
        let record = BenchmarkRecord {
            scenario: "embedding-smoke".to_string(),
            environment: environment(),
            latency: None,
            throughput_items_per_sec: None,
            resources: ResourceMeasurements::default(),
            quality: None,
        };
        record.validate().unwrap();
        assert!(serde_json::to_string(&record).is_ok());
    }

    #[test]
    fn benchmark_record_persists_with_full_environment_identity() {
        let storage = Storage::open(":memory:").unwrap();
        let record = BenchmarkRecord {
            scenario: "embedding-smoke".to_string(),
            environment: environment(),
            latency: None,
            throughput_items_per_sec: None,
            resources: ResourceMeasurements::default(),
            quality: Some(RetrievalQualityMetrics::default()),
        };
        persist_record(
            &storage,
            "run-1",
            &record,
            "smoke_only",
            "2026-08-29T00:00:00Z",
        )
        .unwrap();
        let runs = storage.list_model_benchmark_runs().unwrap();
        assert_eq!(runs[0].model_id, "model");
        assert_eq!(runs[0].role, "embedding");
        assert!(runs[0].synthetic);
        assert_eq!(runs[0].status, "smoke_only");
    }

    #[test]
    fn synthetic_evidence_cannot_be_promoted_to_device_or_production_status() {
        let storage = Storage::open(":memory:").unwrap();
        let record = BenchmarkRecord {
            scenario: "embedding-smoke".to_string(),
            environment: environment(),
            latency: None,
            throughput_items_per_sec: None,
            resources: ResourceMeasurements::default(),
            quality: Some(RetrievalQualityMetrics::default()),
        };
        assert!(
            persist_record(
                &storage,
                "run-device",
                &record,
                BenchmarkStatus::DeviceCertified.as_str(),
                "2026-08-29T00:00:00Z"
            )
            .is_err()
        );
        assert!(
            persist_record(
                &storage,
                "run-production",
                &record,
                BenchmarkStatus::ProductionRecommended.as_str(),
                "2026-08-29T00:00:00Z"
            )
            .is_err()
        );
    }
}
