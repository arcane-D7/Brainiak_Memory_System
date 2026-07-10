//! RATE-6602: Per-tool rate limiting.
//!
//! Implements a token-bucket rate limiter that can enforce per-tool and
//! per-workspace request limits. Each tool (or tool+workspace pair) gets
//! its own `TokenBucket` that refills at a configurable rate.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

// ---------------------------------------------------------------------------
// TokenBucket
// ---------------------------------------------------------------------------

/// A token-bucket rate limiter.
///
/// Tokens accumulate at `refill_rate` per second up to `capacity`.
/// `try_take` refills based on elapsed wall-clock time, then attempts
/// to consume the requested number of tokens.
pub struct TokenBucket {
    capacity: f64,
    tokens: Mutex<f64>,
    refill_rate: f64,
    last_refill: Mutex<Instant>,
}

impl TokenBucket {
    /// Create a new bucket with the given capacity and refill rate.
    ///
    /// The bucket starts full (tokens == capacity).
    pub fn new(capacity: u32, refill_rate: f64) -> Self {
        Self {
            capacity: capacity as f64,
            tokens: Mutex::new(capacity as f64),
            refill_rate,
            last_refill: Mutex::new(Instant::now()),
        }
    }

    /// Refill the bucket based on elapsed time since the last refill.
    fn refill(&self) {
        let mut last = self.last_refill.lock().expect("last_refill mutex poisoned");
        let now = Instant::now();
        let elapsed = now.duration_since(*last).as_secs_f64();
        if elapsed > 0.0 {
            let mut tokens = self.tokens.lock().expect("tokens mutex poisoned");
            *tokens = (*tokens + elapsed * self.refill_rate).min(self.capacity);
            *last = now;
        }
    }

    /// Attempt to consume `tokens` from the bucket.
    ///
    /// Returns `true` if there were enough tokens (they are consumed),
    /// `false` otherwise (no tokens are consumed).
    pub fn try_take(&self, tokens: f64) -> bool {
        self.refill();
        let mut current = self.tokens.lock().expect("tokens mutex poisoned");
        if *current >= tokens {
            *current -= tokens;
            true
        } else {
            false
        }
    }

    /// Returns the current number of available tokens (after refilling).
    pub fn available_tokens(&self) -> f64 {
        self.refill();
        let tokens = self.tokens.lock().expect("tokens mutex poisoned");
        *tokens
    }
}

// ---------------------------------------------------------------------------
// RateLimitConfig
// ---------------------------------------------------------------------------

/// Configuration for the rate limiter.
///
/// `per_tool_limits` maps tool names to `(capacity, refill_rate)` tuples.
/// Tools not in the map use `default_capacity` / `default_refill_rate`.
#[derive(Debug, Clone)]
pub struct RateLimitConfig {
    pub default_capacity: u32,
    pub default_refill_rate: f64,
    pub per_tool_limits: HashMap<String, (u32, f64)>,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            default_capacity: 60,
            default_refill_rate: 1.0, // 1 token/sec → 60/min sustained
            per_tool_limits: HashMap::new(),
        }
    }
}

impl RateLimitConfig {
    /// Create a new config with the given defaults and no per-tool overrides.
    pub fn new(default_capacity: u32, default_refill_rate: f64) -> Self {
        Self {
            default_capacity,
            default_refill_rate,
            per_tool_limits: HashMap::new(),
        }
    }

    /// Add or replace a per-tool limit.
    pub fn with_tool_limit(
        mut self,
        tool: impl Into<String>,
        capacity: u32,
        refill_rate: f64,
    ) -> Self {
        self.per_tool_limits
            .insert(tool.into(), (capacity, refill_rate));
        self
    }

    /// Look up the `(capacity, refill_rate)` for a tool, falling back to defaults.
    fn limits_for(&self, tool_name: &str) -> (u32, f64) {
        self.per_tool_limits
            .get(tool_name)
            .copied()
            .unwrap_or((self.default_capacity, self.default_refill_rate))
    }
}

// ---------------------------------------------------------------------------
// RateLimiter
// ---------------------------------------------------------------------------

/// Per-tool and per-workspace rate limiter.
///
/// Each unique key (tool name, or `tool_name:workspace_id`) gets its own
/// `TokenBucket` created lazily on first access.
pub struct RateLimiter {
    config: RateLimitConfig,
    buckets: Mutex<HashMap<String, TokenBucket>>,
}

impl RateLimiter {
    /// Create a new rate limiter with the given configuration.
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            config,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Check whether a request for `tool_name` is allowed.
    ///
    /// Consumes one token if allowed. Returns `true` when the request
    /// should proceed, `false` when it should be rejected.
    pub fn check(&self, tool_name: &str) -> bool {
        let (capacity, refill_rate) = self.config.limits_for(tool_name);
        let mut buckets = self.buckets.lock().expect("buckets mutex poisoned");
        let bucket = buckets
            .entry(tool_name.to_string())
            .or_insert_with(|| TokenBucket::new(capacity, refill_rate));
        bucket.try_take(1.0)
    }

    /// Check whether a request for `tool_name` in `workspace_id` is allowed.
    ///
    /// Each workspace gets its own set of buckets, so one workspace hitting
    /// the limit does not affect another.
    pub fn check_with_workspace(&self, tool_name: &str, workspace_id: &str) -> bool {
        let key = format!("{tool_name}:{workspace_id}");
        let (capacity, refill_rate) = self.config.limits_for(tool_name);
        let mut buckets = self.buckets.lock().expect("buckets mutex poisoned");
        let bucket = buckets
            .entry(key)
            .or_insert_with(|| TokenBucket::new(capacity, refill_rate));
        bucket.try_take(1.0)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_bucket_allows_burst_up_to_capacity() {
        let bucket = TokenBucket::new(5, 1.0);
        // Bucket starts full — 5 requests should succeed.
        for i in 0..5 {
            assert!(bucket.try_take(1.0), "request {i} should be allowed");
        }
        // 6th request should be denied — bucket is empty.
        assert!(!bucket.try_take(1.0), "6th request should be denied");
    }

    #[test]
    fn test_token_bucket_refills_over_time() {
        let bucket = TokenBucket::new(2, 100.0); // 100 tokens/sec for fast refill
        // Drain the bucket
        assert!(bucket.try_take(2.0));
        assert!(!bucket.try_take(1.0), "bucket should be empty");

        // Wait for refill — 100 tokens/sec means ~10ms for 1 token.
        std::thread::sleep(std::time::Duration::from_millis(20));

        // Should have refilled enough for at least 1 token.
        assert!(
            bucket.try_take(1.0),
            "bucket should have refilled after waiting"
        );
    }

    #[test]
    fn test_rate_limiter_enforces_per_tool_limits() {
        let config = RateLimitConfig::new(100, 1.0).with_tool_limit("expensive_tool", 3, 0.1); // capacity 3, very slow refill
        let limiter = RateLimiter::new(config);

        // 3 requests for expensive_tool should pass
        assert!(limiter.check("expensive_tool"));
        assert!(limiter.check("expensive_tool"));
        assert!(limiter.check("expensive_tool"));
        // 4th should be denied
        assert!(
            !limiter.check("expensive_tool"),
            "4th request to expensive_tool should be rate-limited"
        );
    }

    #[test]
    fn test_rate_limiter_uses_default_for_unconfigured_tools() {
        let config = RateLimitConfig::new(2, 0.01) // capacity 2, very slow refill
            .with_tool_limit("configured_tool", 10, 1.0);
        let limiter = RateLimiter::new(config);

        // unconfigured_tool should use default capacity of 2
        assert!(limiter.check("unconfigured_tool"));
        assert!(limiter.check("unconfigured_tool"));
        assert!(
            !limiter.check("unconfigured_tool"),
            "3rd request should be denied — default capacity is 2"
        );

        // configured_tool has capacity 10 — should allow more
        for _ in 0..5 {
            assert!(limiter.check("configured_tool"));
        }
    }

    #[test]
    fn test_rate_limiter_tracks_per_workspace_separately() {
        let config = RateLimitConfig::new(2, 0.01); // capacity 2, slow refill
        let limiter = RateLimiter::new(config);

        // Drain workspace A's bucket
        assert!(limiter.check_with_workspace("search", "workspace-a"));
        assert!(limiter.check_with_workspace("search", "workspace-a"));
        assert!(
            !limiter.check_with_workspace("search", "workspace-a"),
            "workspace-a should be rate-limited"
        );

        // Workspace B should still have its own full bucket
        assert!(
            limiter.check_with_workspace("search", "workspace-b"),
            "workspace-b should not be affected by workspace-a's usage"
        );
        assert!(
            limiter.check_with_workspace("search", "workspace-b"),
            "workspace-b should still have tokens"
        );
    }

    #[test]
    fn test_available_tokens() {
        let bucket = TokenBucket::new(10, 1.0);
        // Starts full
        assert!((bucket.available_tokens() - 10.0).abs() < 0.01);
        // After taking 3
        bucket.try_take(3.0);
        assert!((bucket.available_tokens() - 7.0).abs() < 0.01);
    }
}
