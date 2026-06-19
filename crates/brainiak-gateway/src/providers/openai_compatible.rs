//! OpenAI-compatible provider adapter.
//!
//! This adapter handles providers that use the standard OpenAI Chat Completions
//! API format (OpenAI, Azure OpenAI, NVIDIA NIM, vLLM, TGI, etc.).
//!
//! The request is forwarded as-is (canonical format is already OpenAI-compatible),
//! and the response is parsed as a standard OpenAI response.

use crate::canonical::BrainiakCanonicalRequest;
use crate::capabilities::ProviderCapabilities;
use crate::config::ModelConfig;
use serde_json::Value;

/// The OpenAI-compatible provider adapter.
///
/// This adapter forwards requests in the standard OpenAI format without
/// any transformation — the canonical format is already OpenAI-compatible.
pub struct OpenAiCompatibleAdapter;

impl OpenAiCompatibleAdapter {
    /// Creates a new OpenAI-compatible adapter.
    pub fn new() -> Self {
        Self
    }

    /// Returns the capabilities of this provider.
    pub fn capabilities() -> ProviderCapabilities {
        ProviderCapabilities::openai_compatible()
    }

    /// Adapts a canonical request to the provider-specific format.
    ///
    /// For OpenAI-compatible providers, this is a no-op — the canonical
    /// format is already OpenAI-compatible.
    pub fn adapt_request(
        &self,
        canonical: &BrainiakCanonicalRequest,
        model_config: Option<&ModelConfig>,
    ) -> Value {
        let mut request = serde_json::to_value(canonical).unwrap_or(Value::Null);

        // Override the model with the upstream model name if configured
        if let Some(cfg) = model_config
            && let Some(obj) = request.as_object_mut()
        {
            obj.insert(
                "model".to_string(),
                Value::String(cfg.upstream_model.clone()),
            );

            // Apply max_completion_tokens if configured
            if let Some(max_tokens) = cfg.max_completion_tokens {
                obj.insert(
                    "max_completion_tokens".to_string(),
                    Value::Number(max_tokens.into()),
                );
                // Remove the older max_tokens field to avoid conflicts
                obj.remove("max_tokens");
            }
        }

        request
    }

    /// Parses a provider response into a JSON value.
    ///
    /// For OpenAI-compatible providers, the response is already in the
    /// correct format — no transformation needed.
    pub fn parse_response(&self, raw: Value) -> Value {
        raw
    }
}

impl Default for OpenAiCompatibleAdapter {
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
            model: "brainiak/home_app/debug".to_string(),
            messages: vec![BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "Hello".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        }
    }

    fn make_model_config() -> ModelConfig {
        serde_yaml::from_str(
            r#"
upstream_model: "gpt-4o"
max_completion_tokens: 8000
"#,
        )
        .unwrap()
    }

    #[test]
    fn capabilities_are_correct() {
        let caps = OpenAiCompatibleAdapter::capabilities();
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(caps.supports_json_schema);
    }

    #[test]
    fn adapt_request_without_model_config() {
        let adapter = OpenAiCompatibleAdapter::new();
        let canonical = make_canonical();
        let adapted = adapter.adapt_request(&canonical, None);

        assert_eq!(adapted["model"], "brainiak/home_app/debug");
    }

    #[test]
    fn adapt_request_overrides_model() {
        let adapter = OpenAiCompatibleAdapter::new();
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["model"], "gpt-4o");
        assert_eq!(adapted["max_completion_tokens"], 8000);
    }

    #[test]
    fn parse_response_is_noop() {
        let adapter = OpenAiCompatibleAdapter::new();
        let response = serde_json::json!({
            "id": "chatcmpl-123",
            "choices": [{"message": {"role": "assistant", "content": "Hi!"}}]
        });
        let parsed = adapter.parse_response(response.clone());
        assert_eq!(parsed, response);
    }
}
