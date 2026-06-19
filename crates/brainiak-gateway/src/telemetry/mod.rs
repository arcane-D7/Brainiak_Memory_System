//! Gateway telemetry subsystem — metrics, persistence, normalization, and benchmarking.

pub mod benchmark;
pub mod metrics;
pub mod normalization;
pub mod storage;

pub use benchmark::{
    BenchmarkCategory, BenchmarkRankings, ModelBenchmark, ModelRanking, ModelStats,
};
pub use metrics::{MetricsCollector, RequestMetrics};
pub use normalization::{CanonicalUsage, UsageNormalizer};
pub use storage::{TelemetryStore, TelemetryStoreError};
