//! Local model provider adapter (e.g. Ollama, llama.cpp).
//!
//! Local models use the OpenAI-compatible API format (Ollama exposes an
//! OpenAI-compatible endpoint). This adapter is a thin wrapper that
//! ensures the model name is set correctly and local-specific options
//! (like context window size) are applied.

use crate::canonical::BrainiakCanonicalRequest;
use crate::capabilities::ProviderCapabilities;
use crate::config::ModelConfig;
use serde_json::Value;

/// The local model provider adapter.
pub struct LocalAdapter;

impl LocalAdapter {
    /// Creates a new local model adapter.
    pub fn new() -> Self {
        Self
    }

    /// Returns the capabilities of a local model provider.
    pub fn capabilities() -> ProviderCapabilities {
        ProviderCapabilities::local()
    }

    /// Adapts a canonical request to the local model format.
    ///
    /// Local models (Ollama) use the OpenAI-compatible format, so the
    /// main transformation is overriding the model name.
    pub fn adapt_request(
        &self,
        canonical: &BrainiakCanonicalRequest,
        model_config: Option<&ModelConfig>,
    ) -> Value {
        let mut request = serde_json::to_value(canonical).unwrap_or(Value::Null);

        if let Some(cfg) = model_config
            && let Some(obj) = request.as_object_mut()
        {
            obj.insert(
                "model".to_string(),
                Value::String(cfg.upstream_model.clone()),
            );

            if let Some(max_tokens) = cfg.max_completion_tokens {
                obj.insert("max_tokens".to_string(), Value::Number(max_tokens.into()));
                obj.remove("max_completion_tokens");
            }
        }

        request
    }

    /// Parses a local model response.
    ///
    /// Local models return standard OpenAI-compatible responses.
    pub fn parse_response(&self, raw: Value) -> Value {
        raw
    }
}

impl Default for LocalAdapter {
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
            model: "brainiak/local/coder".to_string(),
            messages: vec![BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "Write code".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        }
    }

    fn make_model_config() -> ModelConfig {
        serde_yaml::from_str(
            r#"
upstream_model: "qwen2.5-coder:7b"
max_completion_tokens: 4096
"#,
        )
        .unwrap()
    }

    #[test]
    fn capabilities_are_correct() {
        let caps = LocalAdapter::capabilities();
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(!caps.supports_custom_headers);
        assert!(!caps.supports_web_search);
    }

    #[test]
    fn adapt_request_overrides_model() {
        let adapter = LocalAdapter::new();
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["model"], "qwen2.5-coder:7b");
        assert_eq!(adapted["max_tokens"], 4096);
    }

    #[test]
    fn adapt_request_without_model_config() {
        let adapter = LocalAdapter::new();
        let canonical = make_canonical();
        let adapted = adapter.adapt_request(&canonical, None);

        assert_eq!(adapted["model"], "brainiak/local/coder");
    }

    #[test]
    fn parse_response_is_noop() {
        let adapter = LocalAdapter::new();
        let response = serde_json::json!({"choices": [{"message": {"content": "code"}}]});
        assert_eq!(adapter.parse_response(response.clone()), response);
    }
}
