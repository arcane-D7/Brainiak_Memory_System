//! Per-provider cache policy (S76-004).
//!
//! Anthropic supports explicit `cache_control` breakpoints (≤4, tools →
//! system → messages hierarchy). Every other provider caches by stable
//! prefix only. The harness detects the provider kind and applies the best
//! mechanism, controlled by `harness.cache.mode` in brainiak.json.

use crate::context::{ContextBuilder, Section};
use brainiak_core::ModelProviderKind;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// brainiak.json → harness.cache.mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CacheMode {
    /// Detect the best mechanism from the provider kind (default).
    #[default]
    Auto,
    /// Force Anthropic-precise `cache_control` breakpoints.
    Anthropic,
    /// Force prefix-stability discipline only.
    Prefix,
}

/// Running cache accounting for a session.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CacheStats {
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub uncached_tokens: u64,
    pub calls: u64,
}

impl CacheStats {
    pub fn record(&mut self, cache_read: u64, cache_write: u64, uncached: u64) {
        self.cache_read_tokens += cache_read;
        self.cache_write_tokens += cache_write;
        self.uncached_tokens += uncached;
        self.calls += 1;
    }

    /// Hit rate = cache_read / total cached-eligible input tokens.
    pub fn hit_rate(&self) -> f64 {
        let total = self.cache_read_tokens + self.cache_write_tokens + self.uncached_tokens;
        if total == 0 {
            0.0
        } else {
            self.cache_read_tokens as f64 / total as f64
        }
    }
}

/// The cache mechanism selected for the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CachePolicy {
    /// Emit `cache_control: {type: "ephemeral"}` markers at ≤4 boundaries.
    AnthropicPrecise,
    /// No markers; stability is guaranteed by the context engine itself.
    PrefixStability,
}

impl CachePolicy {
    /// Resolve the policy from brainiak.json mode + provider kind.
    pub fn resolve(mode: CacheMode, provider_kind: &ModelProviderKind) -> Self {
        match mode {
            CacheMode::Anthropic => CachePolicy::AnthropicPrecise,
            CacheMode::Prefix => CachePolicy::PrefixStability,
            CacheMode::Auto => match provider_kind {
                ModelProviderKind::Anthropic => CachePolicy::AnthropicPrecise,
                _ => CachePolicy::PrefixStability,
            },
        }
    }

    /// Apply the policy to a context: returns the blocks with
    /// `cache_breakpoint` flags set appropriately.
    ///
    /// Anthropic hierarchy: tools → system → messages, max 4 breakpoints,
    /// placed at the last block of each stable group.
    pub fn apply(&self, ctx: &mut ContextBuilder) {
        match self {
            CachePolicy::PrefixStability => {
                // No markers. Stability is structural.
            }
            CachePolicy::AnthropicPrecise => {
                // Clear any ad-hoc breakpoints and place the canonical set:
                // Tools, SystemPrompt, Memory (prefix), and Messages are the
                // four allowed boundaries; we place 3 leaving room for the
                // final message block growth (append-only keeps prefix hits).
                ctx.add_cache_breakpoint(Section::Tools);
                ctx.add_cache_breakpoint(Section::SystemPrompt);
                ctx.add_cache_breakpoint(Section::Memory);
                // Never breakpoint Messages beyond the third marker: the
                // tail grows every step and would only write new cache
                // entries. 3 breakpoints < 4 limit.
            }
        }
    }

    pub fn is_precise(&self) -> bool {
        matches!(self, CachePolicy::AnthropicPrecise)
    }
}

/// Ring buffer of recent per-call cache stats for session summaries.
#[derive(Debug, Clone)]
pub struct CacheLedger {
    recent: VecDeque<CacheStats>,
    total: CacheStats,
}

impl CacheLedger {
    pub fn new() -> Self {
        Self {
            recent: VecDeque::new(),
            total: CacheStats::default(),
        }
    }

    pub fn record(&mut self, read: u64, write: u64, uncached: u64) {
        self.total.record(read, write, uncached);
        self.recent.push_back(CacheStats {
            cache_read_tokens: read,
            cache_write_tokens: write,
            uncached_tokens: uncached,
            calls: 1,
        });
        if self.recent.len() > 64 {
            self.recent.pop_front();
        }
    }

    pub fn total(&self) -> &CacheStats {
        &self.total
    }

    /// Session-level hit rate (target metric documented as >70%).
    pub fn session_hit_rate(&self) -> f64 {
        self.total.hit_rate()
    }
}

impl Default for CacheLedger {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ModelProviderKind;

    #[test]
    fn auto_detects_anthropic() {
        let p = CachePolicy::resolve(CacheMode::Auto, &ModelProviderKind::Anthropic);
        assert!(p.is_precise());
    }

    #[test]
    fn auto_falls_back_to_prefix_for_others() {
        for kind in [
            ModelProviderKind::OpenAiCompatible,
            ModelProviderKind::OllamaHttp,
            ModelProviderKind::Vllm,
            ModelProviderKind::OpenRouter,
        ] {
            let p = CachePolicy::resolve(CacheMode::Auto, &kind);
            assert!(!p.is_precise(), "{kind:?} must use prefix stability");
        }
    }

    #[test]
    fn explicit_override_wins() {
        let p = CachePolicy::resolve(CacheMode::Prefix, &ModelProviderKind::Anthropic);
        assert!(!p.is_precise());
        let p = CachePolicy::resolve(CacheMode::Anthropic, &ModelProviderKind::OllamaHttp);
        assert!(p.is_precise());
    }

    #[test]
    fn anthropic_policy_places_at_most_three_breakpoints() {
        let mut ctx = ContextBuilder::with_default_sections();
        CachePolicy::AnthropicPrecise.apply(&mut ctx);
        let bps = ctx.cache_breakpoints();
        assert_eq!(bps.len(), 3);
        assert!(bps.contains(&Section::Tools));
        assert!(bps.contains(&Section::SystemPrompt));
        assert!(bps.contains(&Section::Memory));
        assert!(!bps.contains(&Section::Messages));
    }

    #[test]
    fn ledger_hit_rate_math() {
        let mut ledger = CacheLedger::new();
        ledger.record(700, 100, 200);
        let rate = ledger.session_hit_rate();
        assert!(
            (rate - 0.7).abs() < 1e-9,
            "700/(700+100+200)=0.7, got {rate}"
        );
    }
}
