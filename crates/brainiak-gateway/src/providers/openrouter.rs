//! OpenRouter provider adapter.
//!
//! OpenRouter supports provider routing headers and requires specific headers
//! (HTTP-Referer, X-Title) for all requests.
//!
//! This adapter:
//! - Injects OpenRouter routing headers
//! - Forwards the upstream model name
//! - Enforces max_completion_tokens per model

use crate::canonical::BrainiakCanonicalRequest;
use crate::capabilities::ProviderCapabilities;
use crate::config::ModelConfig;
use serde_json::Value;

/// The OpenRouter provider adapter.
pub struct OpenRouterAdapter;

impl OpenRouterAdapter {
    /// Creates a new OpenRouter adapter.
    pub fn new() -> Self {
        Self
    }

    /// Returns the capabilities of the OpenRouter provider.
    pub fn capabilities() -> ProviderCapabilities {
        ProviderCapabilities::openrouter()
    }

    /// Adapts a canonical request to the OpenRouter provider format.
    ///
    /// OpenRouter uses the standard OpenAI format, so the main transformation
    /// is overriding the model name with the upstream model.
    pub fn adapt_request(
        &self,
        canonical: &BrainiakCanonicalRequest,
        model_config: Option<&ModelConfig>,
    ) -> Value {
        let mut request = serde_json::to_value(canonical).unwrap_or(Value::Null);

        if let Some(cfg) = model_config
            && let Some(obj) = request.as_object_mut()
        {
            // Override the model with the upstream model name
            obj.insert(
                "model".to_string(),
                Value::String(cfg.upstream_model.clone()),
            );

            // Apply max_completion_tokens
            if let Some(max_tokens) = cfg.max_completion_tokens {
                obj.insert(
                    "max_completion_tokens".to_string(),
                    Value::Number(max_tokens.into()),
                );
                obj.remove("max_tokens");
            }
        }

        request
    }

    /// Parses an OpenRouter provider response.
    ///
    /// OpenRouter returns standard OpenAI-compatible responses.
    pub fn parse_response(&self, raw: Value) -> Value {
        raw
    }
}

impl Default for OpenRouterAdapter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::BrainiakCanonicalMessage;

    fn make_canonical() -> BrainiakCanonicalRequest {
        BrainiakCanonicalRequest {
            model: "brainiak/llm-worker/fast".to_string(),
            messages: vec![BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "Write a function".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        }
    }

    fn make_model_config() -> ModelConfig {
        serde_yaml::from_str(
            r#"
upstream_model: "deepseek/deepseek-v4-flash:nitro"
max_completion_tokens: 16000
"#,
        )
        .unwrap()
    }

    #[test]
    fn capabilities_are_correct() {
        let caps = OpenRouterAdapter::capabilities();
        assert!(caps.supports_provider_routing);
        assert!(caps.supports_custom_headers);
        assert!(caps.supports_streaming);
    }

    #[test]
    fn adapt_request_overrides_model() {
        let adapter = OpenRouterAdapter::new();
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["model"], "deepseek/deepseek-v4-flash:nitro");
        assert_eq!(adapted["max_completion_tokens"], 16000);
    }

    #[test]
    fn adapt_request_without_model_config() {
        let adapter = OpenRouterAdapter::new();
        let canonical = make_canonical();
        let adapted = adapter.adapt_request(&canonical, None);

        assert_eq!(adapted["model"], "brainiak/llm-worker/fast");
    }

    #[test]
    fn parse_response_is_noop() {
        let adapter = OpenRouterAdapter::new();
        let response = serde_json::json!({"choices": [{"message": {"content": "fn"}}]});
        assert_eq!(adapter.parse_response(response.clone()), response);
    }
}
