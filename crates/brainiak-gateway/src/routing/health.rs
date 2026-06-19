//! Provider health tracking.
//!
//! Tracks per-provider error rate, rate limit count, latency, availability,
//! and consecutive errors to classify providers as Healthy, Degraded, or Unhealthy.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Provider health classification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

/// A snapshot of provider health.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub provider_id: String,
    pub status: HealthStatus,
    pub error_rate: f64,
    pub rate_limit_count: u32,
    pub avg_latency_ms: u64,
    pub availability_pct: f64,
    pub last_check: DateTime<Utc>,
    pub consecutive_errors: u32,
}

#[derive(Debug, Clone, Default)]
struct ProviderMetrics {
    total_requests: u64,
    failures: u64,
    rate_limit_count: u64,
    total_latency_ms: u64,
    consecutive_errors: u32,
}

/// Tracks and reports provider health.
#[derive(Debug, Clone, Default)]
pub struct HealthChecker {
    metrics: HashMap<String, ProviderMetrics>,
}

impl HealthChecker {
    fn classify(error_rate: f64, availability_pct: f64) -> HealthStatus {
        if error_rate > 0.5 || availability_pct < 80.0 {
            HealthStatus::Unhealthy
        } else if error_rate > 0.3 || availability_pct < 95.0 {
            HealthStatus::Degraded
        } else {
            HealthStatus::Healthy
        }
    }

    fn compute_health(provider_id: &str, metrics: &ProviderMetrics) -> ProviderHealth {
        let total_requests = metrics.total_requests;
        let failures = metrics.failures;
        let error_rate = if total_requests == 0 {
            0.0
        } else {
            failures as f64 / total_requests as f64
        };
        let availability_pct = if total_requests == 0 {
            100.0
        } else {
            ((total_requests - failures) as f64 / total_requests as f64) * 100.0
        };
        let avg_latency_ms = metrics
            .total_latency_ms
            .checked_div(total_requests)
            .unwrap_or(0);

        ProviderHealth {
            provider_id: provider_id.to_string(),
            status: Self::classify(error_rate, availability_pct),
            error_rate,
            rate_limit_count: metrics.rate_limit_count as u32,
            avg_latency_ms,
            availability_pct,
            last_check: Utc::now(),
            consecutive_errors: metrics.consecutive_errors,
        }
    }

    /// Records a health observation for a provider and returns the updated snapshot.
    pub fn update_health(
        &mut self,
        provider_id: &str,
        success: bool,
        latency_ms: u64,
        rate_limited: bool,
    ) -> ProviderHealth {
        let metrics = self.metrics.entry(provider_id.to_string()).or_default();
        metrics.total_requests += 1;
        metrics.total_latency_ms += latency_ms;

        if !success {
            metrics.failures += 1;
            metrics.consecutive_errors += 1;
        } else {
            metrics.consecutive_errors = 0;
        }

        if rate_limited {
            metrics.rate_limit_count += 1;
        }

        Self::compute_health(provider_id, metrics)
    }

    /// Returns the current health snapshot for a provider.
    pub fn get_health(&self, provider_id: &str) -> ProviderHealth {
        self.metrics
            .get(provider_id)
            .map(|m| Self::compute_health(provider_id, m))
            .unwrap_or_else(|| ProviderHealth {
                provider_id: provider_id.to_string(),
                status: HealthStatus::Healthy,
                error_rate: 0.0,
                rate_limit_count: 0,
                avg_latency_ms: 0,
                availability_pct: 100.0,
                last_check: Utc::now(),
                consecutive_errors: 0,
            })
    }

    /// Computes the latest health snapshot for a provider without recording a new observation.
    pub fn check_provider(&self, provider_id: &str) -> ProviderHealth {
        self.get_health(provider_id)
    }

    /// Lists all providers that are currently not healthy.
    pub fn list_unhealthy(&self) -> Vec<ProviderHealth> {
        self.metrics
            .iter()
            .map(|(id, m)| Self::compute_health(id, m))
            .filter(|h| h.status != HealthStatus::Healthy)
            .collect()
    }

    /// Returns true if the provider is not Unhealthy.
    pub fn is_available(&self, provider_id: &str) -> bool {
        self.get_health(provider_id).status != HealthStatus::Unhealthy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_provider_is_healthy() {
        let checker = HealthChecker::default();
        let health = checker.check_provider("umans");
        assert_eq!(health.status, HealthStatus::Healthy);
        assert_eq!(health.availability_pct, 100.0);
        assert!(checker.is_available("umans"));
    }

    #[test]
    fn high_error_rate_becomes_unhealthy() {
        let mut checker = HealthChecker::default();
        for _ in 0..10 {
            checker.update_health("umans", false, 100, false);
        }
        let health = checker.check_provider("umans");
        assert_eq!(health.status, HealthStatus::Unhealthy);
        assert!(!checker.is_available("umans"));
        assert!(health.error_rate > 0.5);
    }

    #[test]
    fn moderate_error_rate_becomes_degraded() {
        let mut checker = HealthChecker::default();
        for _ in 0..3 {
            checker.update_health("umans", false, 100, false);
        }
        for _ in 0..17 {
            checker.update_health("umans", true, 100, false);
        }
        let health = checker.check_provider("umans");
        assert_eq!(health.status, HealthStatus::Degraded);
        assert!(health.availability_pct >= 80.0 && health.availability_pct < 95.0);
    }

    #[test]
    fn low_availability_becomes_degraded() {
        let mut checker = HealthChecker::default();
        for _ in 0..11 {
            checker.update_health("umans", false, 100, false);
        }
        for _ in 0..189 {
            checker.update_health("umans", true, 100, false);
        }
        let health = checker.check_provider("umans");
        assert_eq!(health.status, HealthStatus::Degraded);
        assert!(health.availability_pct >= 90.0 && health.availability_pct < 95.0);
    }

    #[test]
    fn all_success_stays_healthy() {
        let mut checker = HealthChecker::default();
        for _ in 0..20 {
            checker.update_health("umans", true, 50, false);
        }
        let health = checker.check_provider("umans");
        assert_eq!(health.status, HealthStatus::Healthy);
        assert!(health.error_rate < f64::EPSILON);
        assert_eq!(health.consecutive_errors, 0);
        assert_eq!(health.avg_latency_ms, 50);
    }

    #[test]
    fn rate_limits_are_tracked() {
        let mut checker = HealthChecker::default();
        checker.update_health("umans", false, 100, true);
        let health = checker.check_provider("umans");
        assert_eq!(health.rate_limit_count, 1);
    }

    #[test]
    fn consecutive_errors_are_tracked() {
        let mut checker = HealthChecker::default();
        for _ in 0..3 {
            checker.update_health("umans", false, 100, false);
        }
        let health = checker.check_provider("umans");
        assert_eq!(health.consecutive_errors, 3);

        checker.update_health("umans", true, 100, false);
        let health2 = checker.check_provider("umans");
        assert_eq!(health2.consecutive_errors, 0);
    }

    #[test]
    fn list_unhealthy_filters_correctly() {
        let mut checker = HealthChecker::default();
        for _ in 0..10 {
            checker.update_health("umans", false, 100, false);
        }
        checker.update_health("openrouter", true, 100, false);

        let unhealthy = checker.list_unhealthy();
        assert_eq!(unhealthy.len(), 1);
        assert_eq!(unhealthy[0].provider_id, "umans");
    }

    #[test]
    fn health_snapshot_is_cloned_independently() {
        let mut checker = HealthChecker::default();
        let health1 = checker.update_health("umans", true, 100, false);
        let health2 = checker.check_provider("umans");
        assert_eq!(health1.status, health2.status);
    }
}
