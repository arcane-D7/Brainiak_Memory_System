//! Usage normalization across provider-specific response shapes.
//!
//! Providers report token usage with different field names. This module flattens
//! the most common shapes into a single `CanonicalUsage` struct.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Normalized token usage regardless of upstream provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    pub reasoning_tokens: u32,
    pub cached_input_tokens: u32,
    pub cache_creation_tokens: u32,
    pub provider_raw_usage: Value,
}

impl Default for CanonicalUsage {
    fn default() -> Self {
        Self {
            prompt_tokens: 0,
            completion_tokens: 0,
            total_tokens: 0,
            reasoning_tokens: 0,
            cached_input_tokens: 0,
            cache_creation_tokens: 0,
            provider_raw_usage: Value::Null,
        }
    }
}

/// Normalizes provider-specific usage payloads.
pub struct UsageNormalizer;

impl UsageNormalizer {
    /// Dispatches to the provider-specific normalizer.
    pub fn normalize(provider: &str, raw: &Value) -> CanonicalUsage {
        match provider.to_ascii_lowercase().as_str() {
            "openai" => Self::normalize_openai(raw),
            "anthropic" => Self::normalize_anthropic(raw),
            "openrouter" => Self::normalize_openrouter(raw),
            "umans" => Self::normalize_umans(raw),
            _ => Self::normalize_openai(raw),
        }
    }

    /// Normalizes OpenAI / OpenAI-compatible usage objects.
    ///
    /// Expected shape:
    /// ```json
    /// {
    ///   "prompt_tokens": 10,
    ///   "completion_tokens": 20,
    ///   "total_tokens": 30,
    ///   "completion_tokens_details": { "reasoning_tokens": 5 },
    ///   "prompt_tokens_details": { "cached_tokens": 3 }
    /// }
    /// ```
    pub fn normalize_openai(raw: &Value) -> CanonicalUsage {
        let mut usage = CanonicalUsage::default();
        if let Some(obj) = raw.as_object() {
            usage.prompt_tokens = obj
                .get("prompt_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            usage.completion_tokens = obj
                .get("completion_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            usage.total_tokens = obj
                .get("total_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(usage.prompt_tokens as u64 + usage.completion_tokens as u64)
                as u32;
            if let Some(details) = obj
                .get("completion_tokens_details")
                .and_then(|v| v.as_object())
            {
                usage.reasoning_tokens = details
                    .get("reasoning_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32;
            }
            if let Some(details) = obj.get("prompt_tokens_details").and_then(|v| v.as_object()) {
                usage.cached_input_tokens = details
                    .get("cached_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32;
            }
        }
        usage.provider_raw_usage = raw.clone();
        usage
    }

    /// Normalizes Anthropic usage objects.
    ///
    /// Expected shape:
    /// ```json
    /// {
    ///   "input_tokens": 10,
    ///   "output_tokens": 20,
    ///   "usage": {
    ///     "input_tokens": 10,
    ///     "output_tokens": 20,
    ///     "cache_read_input_tokens": 3,
    ///     "cache_creation_input_tokens": 2
    ///   }
    /// }
    /// ```
    pub fn normalize_anthropic(raw: &Value) -> CanonicalUsage {
        let obj = if let Some(outer) = raw.as_object() {
            outer.get("usage").unwrap_or(raw)
        } else {
            raw
        };
        let mut usage = CanonicalUsage::default();
        if let Some(inner) = obj.as_object() {
            usage.prompt_tokens = inner
                .get("input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            usage.completion_tokens = inner
                .get("output_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            usage.total_tokens = inner
                .get("total_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(usage.prompt_tokens as u64 + usage.completion_tokens as u64)
                as u32;
            usage.cached_input_tokens = inner
                .get("cache_read_input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            usage.cache_creation_tokens = inner
                .get("cache_creation_input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
        }
        usage.provider_raw_usage = raw.clone();
        usage
    }

    /// Normalizes OpenRouter usage objects.
    ///
    /// OpenRouter returns a nested `usage` block similar to OpenAI but may also
    /// include `generation_time` and `cache` fields.
    pub fn normalize_openrouter(raw: &Value) -> CanonicalUsage {
        let mut usage = if let Some(obj) = raw.as_object() {
            if let Some(inner) = obj.get("usage") {
                Self::normalize_openai(inner)
            } else {
                Self::normalize_openai(raw)
            }
        } else {
            CanonicalUsage::default()
        };
        usage.provider_raw_usage = raw.clone();
        usage
    }

    /// Normalizes Umans usage objects.
    ///
    /// Expected shape:
    /// ```json
    /// {
    ///   "prompt_tokens": 10,
    ///   "completion_tokens": 20,
    ///   "total_tokens": 30
    /// }
    /// ```
    pub fn normalize_umans(raw: &Value) -> CanonicalUsage {
        Self::normalize_openai(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_openai() {
        let raw = json!({
            "prompt_tokens": 100,
            "completion_tokens": 50,
            "total_tokens": 150,
            "completion_tokens_details": { "reasoning_tokens": 20 },
            "prompt_tokens_details": { "cached_tokens": 10 }
        });
        let u = UsageNormalizer::normalize_openai(&raw);
        assert_eq!(u.prompt_tokens, 100);
        assert_eq!(u.completion_tokens, 50);
        assert_eq!(u.total_tokens, 150);
        assert_eq!(u.reasoning_tokens, 20);
        assert_eq!(u.cached_input_tokens, 10);
    }

    #[test]
    fn normalizes_anthropic() {
        let raw = json!({
            "usage": {
                "input_tokens": 80,
                "output_tokens": 40,
                "cache_read_input_tokens": 30,
                "cache_creation_input_tokens": 5
            }
        });
        let u = UsageNormalizer::normalize_anthropic(&raw);
        assert_eq!(u.prompt_tokens, 80);
        assert_eq!(u.completion_tokens, 40);
        assert_eq!(u.total_tokens, 120);
        assert_eq!(u.cached_input_tokens, 30);
        assert_eq!(u.cache_creation_tokens, 5);
    }

    #[test]
    fn normalizes_openrouter_nested() {
        let raw = json!({
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 20,
                "total_tokens": 30
            },
            "model": "openrouter/model"
        });
        let u = UsageNormalizer::normalize_openrouter(&raw);
        assert_eq!(u.prompt_tokens, 10);
        assert_eq!(u.total_tokens, 30);
    }

    #[test]
    fn normalizes_umans() {
        let raw = json!({
            "prompt_tokens": 5,
            "completion_tokens": 15,
            "total_tokens": 20
        });
        let u = UsageNormalizer::normalize_umans(&raw);
        assert_eq!(u.prompt_tokens, 5);
        assert_eq!(u.completion_tokens, 15);
        assert_eq!(u.total_tokens, 20);
    }

    #[test]
    fn dispatch_falls_back_to_openai() {
        let raw = json!({ "prompt_tokens": 7, "completion_tokens": 3, "total_tokens": 10 });
        let u = UsageNormalizer::normalize("unknown", &raw);
        assert_eq!(u.prompt_tokens, 7);
        assert_eq!(u.completion_tokens, 3);
        assert_eq!(u.total_tokens, 10);
    }

    #[test]
    fn handles_null_usage() {
        let u = UsageNormalizer::normalize("openai", &Value::Null);
        assert_eq!(u.prompt_tokens, 0);
        assert_eq!(u.completion_tokens, 0);
        assert_eq!(u.total_tokens, 0);
    }
}
