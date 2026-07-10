//! METR-6504: Real-time cache metrics export.
//!
//! Aggregates statistics from multiple sources (L1/L2 cache, eviction,
//! distributed L3 cache, tool dispatches, pipeline executions) and exports
//! them in Prometheus text format or JSON.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::distributed_cache::DistributedCacheStats;
use crate::kv_cache::{CacheStats, EvictionStats};

// ---------------------------------------------------------------------------
// MetricsCollector
// ---------------------------------------------------------------------------

/// Aggregates metrics from multiple Brainiak subsystems.
///
/// Holds `Arc` references to the live stats objects so that counters
/// are always up-to-date when exported. Additional counters for tool
/// dispatches, pipeline executions, and latency are tracked internally.
pub struct MetricsCollector {
    cache_stats: Arc<CacheStats>,
    eviction_stats: Arc<EvictionStats>,
    distributed_stats: Option<Arc<DistributedCacheStats>>,
    tool_dispatches: AtomicU64,
    pipeline_executions: AtomicU64,
    tool_latency_sum_ms: AtomicU64,
    tool_latency_count: AtomicU64,
}

impl MetricsCollector {
    /// Create a new metrics collector with cache and eviction stats.
    pub fn new(cache_stats: Arc<CacheStats>, eviction_stats: Arc<EvictionStats>) -> Self {
        Self {
            cache_stats,
            eviction_stats,
            distributed_stats: None,
            tool_dispatches: AtomicU64::new(0),
            pipeline_executions: AtomicU64::new(0),
            tool_latency_sum_ms: AtomicU64::new(0),
            tool_latency_count: AtomicU64::new(0),
        }
    }

    /// Attach distributed cache stats to the collector.
    pub fn with_distributed(distributed_stats: Arc<DistributedCacheStats>) -> Self {
        // This is a builder-style constructor that creates a collector with
        // fresh cache/eviction stats and the given distributed stats.
        // In practice, callers will usually use `set_distributed` on an
        // existing collector, but this satisfies the API requirement.
        Self {
            cache_stats: Arc::new(CacheStats::new()),
            eviction_stats: Arc::new(EvictionStats::new()),
            distributed_stats: Some(distributed_stats),
            tool_dispatches: AtomicU64::new(0),
            pipeline_executions: AtomicU64::new(0),
            tool_latency_sum_ms: AtomicU64::new(0),
            tool_latency_count: AtomicU64::new(0),
        }
    }

    /// Set or replace the distributed cache stats reference.
    pub fn set_distributed(&mut self, stats: Arc<DistributedCacheStats>) {
        self.distributed_stats = Some(stats);
    }

    /// Record a tool dispatch.
    pub fn record_tool_dispatch(&self) {
        self.tool_dispatches.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a pipeline execution.
    pub fn record_pipeline_execution(&self) {
        self.pipeline_executions.fetch_add(1, Ordering::Relaxed);
    }

    /// Record tool latency in milliseconds.
    pub fn record_tool_latency(&self, ms: u64) {
        self.tool_latency_sum_ms.fetch_add(ms, Ordering::Relaxed);
        self.tool_latency_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Export all metrics in Prometheus text exposition format.
    ///
    /// Produces lines like:
    /// ```text
    /// # HELP brainiak_cache_l1_hits Total L1 cache hits
    /// # TYPE brainiak_cache_l1_hits counter
    /// brainiak_cache_l1_hits 1234
    /// ```
    pub fn export_prometheus(&self) -> String {
        let l1_hits = self.cache_stats.l1_hits.load(Ordering::Relaxed);
        let l1_misses = self.cache_stats.l1_misses.load(Ordering::Relaxed);
        let l2_hits = self.cache_stats.l2_hits.load(Ordering::Relaxed);
        let l2_misses = self.cache_stats.l2_misses.load(Ordering::Relaxed);
        let l2_promotions = self.cache_stats.l2_promotions.load(Ordering::Relaxed);
        let evictions = self.cache_stats.evictions.load(Ordering::Relaxed);
        let l2_inserts = self.cache_stats.l2_inserts.load(Ordering::Relaxed);
        let evicted_count = self.eviction_stats.evicted_count.load(Ordering::Relaxed);
        let tool_dispatches = self.tool_dispatches.load(Ordering::Relaxed);
        let pipeline_executions = self.pipeline_executions.load(Ordering::Relaxed);
        let latency_sum = self.tool_latency_sum_ms.load(Ordering::Relaxed);
        let latency_count = self.tool_latency_count.load(Ordering::Relaxed);
        let avg_latency = if latency_count > 0 {
            latency_sum as f64 / latency_count as f64
        } else {
            0.0
        };

        let mut out = String::with_capacity(2048);

        // L1 cache metrics
        out.push_str("# HELP brainiak_cache_l1_hits Total L1 cache hits\n");
        out.push_str("# TYPE brainiak_cache_l1_hits counter\n");
        out.push_str(&format!("brainiak_cache_l1_hits {l1_hits}\n\n"));

        out.push_str("# HELP brainiak_cache_l1_misses Total L1 cache misses\n");
        out.push_str("# TYPE brainiak_cache_l1_misses counter\n");
        out.push_str(&format!("brainiak_cache_l1_misses {l1_misses}\n\n"));

        // L2 cache metrics
        out.push_str("# HELP brainiak_cache_l2_hits Total L2 (SQLite) cache hits\n");
        out.push_str("# TYPE brainiak_cache_l2_hits counter\n");
        out.push_str(&format!("brainiak_cache_l2_hits {l2_hits}\n\n"));

        out.push_str("# HELP brainiak_cache_l2_misses Total L2 cache misses\n");
        out.push_str("# TYPE brainiak_cache_l2_misses counter\n");
        out.push_str(&format!("brainiak_cache_l2_misses {l2_misses}\n\n"));

        out.push_str("# HELP brainiak_cache_l2_promotions Total L2 to L1 promotions\n");
        out.push_str("# TYPE brainiak_cache_l2_promotions counter\n");
        out.push_str(&format!("brainiak_cache_l2_promotions {l2_promotions}\n\n"));

        out.push_str("# HELP brainiak_cache_l2_inserts Total L2 inserts\n");
        out.push_str("# TYPE brainiak_cache_l2_inserts counter\n");
        out.push_str(&format!("brainiak_cache_l2_inserts {l2_inserts}\n\n"));

        // Eviction metrics
        out.push_str("# HELP brainiak_cache_evictions Total cache evictions\n");
        out.push_str("# TYPE brainiak_cache_evictions counter\n");
        out.push_str(&format!("brainiak_cache_evictions {evictions}\n\n"));

        out.push_str("# HELP brainiak_cache_evicted_count Total entries evicted by policy\n");
        out.push_str("# TYPE brainiak_cache_evicted_count counter\n");
        out.push_str(&format!("brainiak_cache_evicted_count {evicted_count}\n\n"));

        // L3 distributed cache metrics (if available)
        if let Some(ref dist) = self.distributed_stats {
            let l3_hits = dist.l3_hits.load(Ordering::Relaxed);
            let l3_misses = dist.l3_misses.load(Ordering::Relaxed);
            let l3_errors = dist.l3_errors.load(Ordering::Relaxed);

            out.push_str("# HELP brainiak_cache_l3_hits Total L3 distributed cache hits\n");
            out.push_str("# TYPE brainiak_cache_l3_hits counter\n");
            out.push_str(&format!("brainiak_cache_l3_hits {l3_hits}\n\n"));

            out.push_str("# HELP brainiak_cache_l3_misses Total L3 distributed cache misses\n");
            out.push_str("# TYPE brainiak_cache_l3_misses counter\n");
            out.push_str(&format!("brainiak_cache_l3_misses {l3_misses}\n\n"));

            out.push_str("# HELP brainiak_cache_l3_errors Total L3 distributed cache errors\n");
            out.push_str("# TYPE brainiak_cache_l3_errors counter\n");
            out.push_str(&format!("brainiak_cache_l3_errors {l3_errors}\n\n"));
        }

        // Tool dispatch metrics
        out.push_str("# HELP brainiak_tool_dispatches_total Total tool dispatches\n");
        out.push_str("# TYPE brainiak_tool_dispatches_total counter\n");
        out.push_str(&format!(
            "brainiak_tool_dispatches_total {tool_dispatches}\n\n"
        ));

        // Pipeline execution metrics
        out.push_str("# HELP brainiak_pipeline_executions_total Total pipeline executions\n");
        out.push_str("# TYPE brainiak_pipeline_executions_total counter\n");
        out.push_str(&format!(
            "brainiak_pipeline_executions_total {pipeline_executions}\n\n"
        ));

        // Tool latency metrics
        out.push_str("# HELP brainiak_tool_latency_ms_total Total tool latency in milliseconds\n");
        out.push_str("# TYPE brainiak_tool_latency_ms_total counter\n");
        out.push_str(&format!("brainiak_tool_latency_ms_total {latency_sum}\n\n"));

        out.push_str("# HELP brainiak_tool_latency_count Total tool latency measurements\n");
        out.push_str("# TYPE brainiak_tool_latency_count counter\n");
        out.push_str(&format!("brainiak_tool_latency_count {latency_count}\n\n"));

        out.push_str("# HELP brainiak_tool_latency_avg_ms Average tool latency in milliseconds\n");
        out.push_str("# TYPE brainiak_tool_latency_avg_ms gauge\n");
        out.push_str(&format!("brainiak_tool_latency_avg_ms {avg_latency}\n"));

        out
    }

    /// Export all metrics as a JSON snapshot.
    pub fn export_json(&self) -> serde_json::Value {
        let l1_hits = self.cache_stats.l1_hits.load(Ordering::Relaxed);
        let l1_misses = self.cache_stats.l1_misses.load(Ordering::Relaxed);
        let l1_total = l1_hits + l1_misses;
        let l2_hits = self.cache_stats.l2_hits.load(Ordering::Relaxed);
        let l2_misses = self.cache_stats.l2_misses.load(Ordering::Relaxed);
        let l2_total = l2_hits + l2_misses;
        let latency_sum = self.tool_latency_sum_ms.load(Ordering::Relaxed);
        let latency_count = self.tool_latency_count.load(Ordering::Relaxed);

        let mut json = serde_json::json!({
            "cache": {
                "l1": {
                    "hits": l1_hits,
                    "misses": l1_misses,
                    "hit_ratio": if l1_total > 0 { l1_hits as f64 / l1_total as f64 } else { 0.0 },
                },
                "l2": {
                    "hits": l2_hits,
                    "misses": l2_misses,
                    "hit_ratio": if l2_total > 0 { l2_hits as f64 / l2_total as f64 } else { 0.0 },
                },
                "l2_promotions": self.cache_stats.l2_promotions.load(Ordering::Relaxed),
                "l2_inserts": self.cache_stats.l2_inserts.load(Ordering::Relaxed),
                "evictions": self.cache_stats.evictions.load(Ordering::Relaxed),
                "evicted_count": self.eviction_stats.evicted_count.load(Ordering::Relaxed),
            },
            "tools": {
                "dispatches": self.tool_dispatches.load(Ordering::Relaxed),
                "pipeline_executions": self.pipeline_executions.load(Ordering::Relaxed),
                "latency_ms_total": latency_sum,
                "latency_count": latency_count,
                "latency_avg_ms": if latency_count > 0 {
                    latency_sum as f64 / latency_count as f64
                } else {
                    0.0
                },
            },
        });

        if let Some(ref dist) = self.distributed_stats {
            let l3_hits = dist.l3_hits.load(Ordering::Relaxed);
            let l3_misses = dist.l3_misses.load(Ordering::Relaxed);
            let l3_total = l3_hits + l3_misses;
            if let serde_json::Value::Object(ref mut map) = json {
                map.insert(
                    "distributed".to_string(),
                    serde_json::json!({
                        "l3_hits": l3_hits,
                        "l3_misses": l3_misses,
                        "l3_errors": dist.l3_errors.load(Ordering::Relaxed),
                        "hit_ratio": if l3_total > 0 { l3_hits as f64 / l3_total as f64 } else { 0.0 },
                    }),
                );
            }
        }

        json
    }

    /// Reset all internal counters (tool dispatches, pipeline executions, latency).
    ///
    /// Note: cache and eviction stats are shared references and must be
    /// reset independently via their own `reset()` methods.
    pub fn reset(&self) {
        self.tool_dispatches.store(0, Ordering::Relaxed);
        self.pipeline_executions.store(0, Ordering::Relaxed);
        self.tool_latency_sum_ms.store(0, Ordering::Relaxed);
        self.tool_latency_count.store(0, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_collector() -> MetricsCollector {
        MetricsCollector::new(Arc::new(CacheStats::new()), Arc::new(EvictionStats::new()))
    }

    #[test]
    fn record_tool_dispatch_increments_counter() {
        let collector = make_collector();
        collector.record_tool_dispatch();
        collector.record_tool_dispatch();
        collector.record_tool_dispatch();
        assert_eq!(collector.tool_dispatches.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn record_pipeline_execution_increments_counter() {
        let collector = make_collector();
        collector.record_pipeline_execution();
        assert_eq!(collector.pipeline_executions.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn record_tool_latency_tracks_sum_and_count() {
        let collector = make_collector();
        collector.record_tool_latency(100);
        collector.record_tool_latency(200);
        collector.record_tool_latency(300);

        assert_eq!(collector.tool_latency_sum_ms.load(Ordering::Relaxed), 600);
        assert_eq!(collector.tool_latency_count.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn export_prometheus_contains_expected_metrics() {
        let collector = make_collector();
        collector.cache_stats.record_l1_hit();
        collector.cache_stats.record_l1_hit();
        collector.cache_stats.record_l1_miss();
        collector.record_tool_dispatch();
        collector.record_tool_latency(50);

        let prom = collector.export_prometheus();

        assert!(prom.contains("# HELP brainiak_cache_l1_hits"));
        assert!(prom.contains("# TYPE brainiak_cache_l1_hits counter"));
        assert!(prom.contains("brainiak_cache_l1_hits 2"));
        assert!(prom.contains("brainiak_cache_l1_misses 1"));
        assert!(prom.contains("brainiak_tool_dispatches_total 1"));
        assert!(prom.contains("brainiak_tool_latency_ms_total 50"));
        assert!(prom.contains("brainiak_tool_latency_avg_ms 50"));
    }

    #[test]
    fn export_prometheus_includes_l3_when_distributed_stats_present() {
        let dist_stats = Arc::new(DistributedCacheStats::new());
        let mut collector = make_collector();
        collector.set_distributed(dist_stats.clone());
        dist_stats.record_l3_hit();
        dist_stats.record_l3_miss();

        let prom = collector.export_prometheus();
        assert!(prom.contains("brainiak_cache_l3_hits 1"));
        assert!(prom.contains("brainiak_cache_l3_misses 1"));
    }

    #[test]
    fn export_prometheus_omits_l3_when_no_distributed_stats() {
        let collector = make_collector();
        let prom = collector.export_prometheus();
        assert!(!prom.contains("brainiak_cache_l3_"));
    }

    #[test]
    fn export_json_has_expected_structure() {
        let collector = make_collector();
        collector.cache_stats.record_l1_hit();
        collector.record_tool_dispatch();
        collector.record_tool_latency(100);

        let json = collector.export_json();

        assert_eq!(json["cache"]["l1"]["hits"], 1);
        assert_eq!(json["tools"]["dispatches"], 1);
        assert_eq!(json["tools"]["latency_ms_total"], 100);
        assert_eq!(json["tools"]["latency_count"], 1);
        assert_eq!(json["tools"]["latency_avg_ms"], 100.0);
    }

    #[test]
    fn export_json_includes_distributed_when_present() {
        let dist_stats = Arc::new(DistributedCacheStats::new());
        let mut collector = make_collector();
        collector.set_distributed(dist_stats.clone());
        dist_stats.record_l3_hit();
        dist_stats.record_l3_error();

        let json = collector.export_json();
        assert_eq!(json["distributed"]["l3_hits"], 1);
        assert_eq!(json["distributed"]["l3_errors"], 1);
    }

    #[test]
    fn reset_clears_internal_counters() {
        let collector = make_collector();
        collector.record_tool_dispatch();
        collector.record_pipeline_execution();
        collector.record_tool_latency(50);

        collector.reset();

        assert_eq!(collector.tool_dispatches.load(Ordering::Relaxed), 0);
        assert_eq!(collector.pipeline_executions.load(Ordering::Relaxed), 0);
        assert_eq!(collector.tool_latency_sum_ms.load(Ordering::Relaxed), 0);
        assert_eq!(collector.tool_latency_count.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn with_distributed_constructor_works() {
        let dist_stats = Arc::new(DistributedCacheStats::new());
        let collector = MetricsCollector::with_distributed(dist_stats);

        let json = collector.export_json();
        assert!(json.get("distributed").is_some());
    }
}
