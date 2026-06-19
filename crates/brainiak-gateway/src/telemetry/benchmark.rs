//! Model benchmarking & ranking for the gateway observability dashboard.
//!
//! Aggregates per-model statistics into category rankings that help users pick
//! the best model for a given task.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A benchmarking category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BenchmarkCategory {
    BestForDebugging,
    BestForLargeContext,
    BestForLowLatency,
    BestForLowCost,
    BestForToolCalls,
    BestForWebSearch,
    MostStable,
    HighestErrorRate,
}

/// Aggregated statistics for a single(provider, model) pair.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelStats {
    pub model: String,
    pub provider: String,
    pub p50_latency_ms: u64,
    pub p95_latency_ms: u64,
    pub avg_tokens_per_second: f64,
    pub error_rate: f64,
    pub rate_limit_rate: f64,
    pub cost_per_1k_requests: f64,
    pub avg_injected_context: f64,
    pub total_requests: u32,
}

/// A single ranking entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRanking {
    pub model: String,
    pub provider: String,
    pub score: f64,
    pub rank: u32,
}

/// Rankings grouped by category.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkRankings {
    pub rankings: HashMap<BenchmarkCategory, Vec<ModelRanking>>,
}

/// Generates category rankings from model stats.
#[derive(Debug, Default)]
pub struct ModelBenchmark;

impl ModelBenchmark {
    /// Generates `BenchmarkRankings` from a slice of `ModelStats`.
    pub fn generate_rankings(stats: &[ModelStats]) -> BenchmarkRankings {
        let mut rankings = HashMap::new();
        let categories = [
            BenchmarkCategory::BestForDebugging,
            BenchmarkCategory::BestForLargeContext,
            BenchmarkCategory::BestForLowLatency,
            BenchmarkCategory::BestForLowCost,
            BenchmarkCategory::BestForToolCalls,
            BenchmarkCategory::BestForWebSearch,
            BenchmarkCategory::MostStable,
            BenchmarkCategory::HighestErrorRate,
        ];

        for category in categories {
            let mut scored: Vec<(f64, &ModelStats)> = stats
                .iter()
                .map(|s| (Self::score_for_category(category, s), s))
                .collect();
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

            let ranked: Vec<ModelRanking> = scored
                .into_iter()
                .enumerate()
                .map(|(idx, (score, s))| ModelRanking {
                    model: s.model.clone(),
                    provider: s.provider.clone(),
                    score: Self::round(score),
                    rank: (idx + 1) as u32,
                })
                .collect();
            rankings.insert(category, ranked);
        }

        BenchmarkRankings { rankings }
    }

    fn score_for_category(category: BenchmarkCategory, stats: &ModelStats) -> f64 {
        match category {
            BenchmarkCategory::BestForDebugging => {
                // Prefer stable, low-latency models with few errors.
                (1.0 - stats.error_rate) * 0.6
                    + (1.0 / (1.0 + stats.p95_latency_ms as f64 / 1000.0)) * 0.4
            }
            BenchmarkCategory::BestForLargeContext => {
                // Correlate with high injected context tolerance (proxy: low relative latency with high context).
                stats.avg_injected_context * 0.5
                    + (stats.total_requests as f64).ln_1p() * 0.3
                    + (1.0 - stats.error_rate) * 0.2
            }
            BenchmarkCategory::BestForLowLatency => {
                1.0 / (1.0 + stats.p50_latency_ms as f64 / 1000.0)
            }
            BenchmarkCategory::BestForLowCost => 1.0 / (1.0 + stats.cost_per_1k_requests),
            BenchmarkCategory::BestForToolCalls => {
                // Lower errors + moderate latency are good for tool loops.
                (1.0 - stats.error_rate) * 0.7
                    + (1.0 / (1.0 + stats.p95_latency_ms as f64 / 1000.0)) * 0.3
            }
            BenchmarkCategory::BestForWebSearch => {
                // Stability and throughput matter for search-augmented calls.
                stats.avg_tokens_per_second * 0.4
                    + (1.0 - stats.error_rate) * 0.4
                    + (1.0 - stats.rate_limit_rate) * 0.2
            }
            BenchmarkCategory::MostStable => 1.0 - stats.error_rate,
            BenchmarkCategory::HighestErrorRate => stats.error_rate,
        }
    }

    fn round(value: f64) -> f64 {
        (value * 1000.0).round() / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_stats(model: &str, provider: &str, latency: u64, error_rate: f64) -> ModelStats {
        ModelStats {
            model: model.to_string(),
            provider: provider.to_string(),
            p50_latency_ms: latency,
            p95_latency_ms: latency * 2,
            avg_tokens_per_second: 100.0,
            error_rate,
            rate_limit_rate: 0.0,
            cost_per_1k_requests: 5.0,
            avg_injected_context: 1000.0,
            total_requests: 100,
        }
    }

    #[test]
    fn ranking_has_all_categories() {
        let stats = vec![
            make_stats("fast", "openai", 100, 0.01),
            make_stats("slow", "anthropic", 2000, 0.05),
        ];
        let rankings = ModelBenchmark::generate_rankings(&stats);
        assert_eq!(rankings.rankings.len(), 8);
    }

    #[test]
    fn best_for_low_latency_ranks_fast_first() {
        let stats = vec![
            make_stats("fast", "openai", 100, 0.01),
            make_stats("slow", "anthropic", 2000, 0.05),
        ];
        let rankings = ModelBenchmark::generate_rankings(&stats);
        let low_latency = rankings
            .rankings
            .get(&BenchmarkCategory::BestForLowLatency)
            .unwrap();
        assert_eq!(low_latency[0].model, "fast");
        assert_eq!(low_latency[0].rank, 1);
    }

    #[test]
    fn most_stable_prefers_low_error_rate() {
        let stats = vec![
            make_stats("stable", "openai", 500, 0.0),
            make_stats("unstable", "anthropic", 500, 0.2),
        ];
        let rankings = ModelBenchmark::generate_rankings(&stats);
        let stable = rankings
            .rankings
            .get(&BenchmarkCategory::MostStable)
            .unwrap();
        assert_eq!(stable[0].model, "stable");
    }

    #[test]
    fn highest_error_rate_ranks_by_errors() {
        let stats = vec![
            make_stats("a", "openai", 500, 0.1),
            make_stats("b", "anthropic", 500, 0.4),
        ];
        let rankings = ModelBenchmark::generate_rankings(&stats);
        let errors = rankings
            .rankings
            .get(&BenchmarkCategory::HighestErrorRate)
            .unwrap();
        assert_eq!(errors[0].model, "b");
    }

    #[test]
    fn rankings_are_sorted_by_rank() {
        let stats = vec![
            make_stats("a", "openai", 500, 0.1),
            make_stats("b", "anthropic", 500, 0.4),
            make_stats("c", "umans", 500, 0.2),
        ];
        let rankings = ModelBenchmark::generate_rankings(&stats);
        let stable = rankings
            .rankings
            .get(&BenchmarkCategory::MostStable)
            .unwrap();
        for (i, entry) in stable.iter().enumerate() {
            assert_eq!(entry.rank, (i + 1) as u32);
        }
    }
}
