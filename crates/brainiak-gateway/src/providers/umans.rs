//! Umans provider adapter.
//!
//! The Umans provider supports reasoning effort, web search, and custom headers
//! that the Copilot BYOK interface cannot expose natively.
//!
//! This adapter:
//! - Injects the `X-Umans-Websearch-Provider` header when web search is needed
//! - Passes the `reasoning_effort` parameter to the provider
//! - Enforces `max_completion_tokens` per model

use crate::canonical::BrainiakCanonicalRequest;
use crate::capabilities::ProviderCapabilities;
use crate::config::ModelConfig;
use serde_json::Value;

/// The Umans provider adapter.
pub struct UmansAdapter {
    /// Whether the request needs web search.
    needs_web_search: bool,
}

impl UmansAdapter {
    /// Creates a new Umans adapter.
    pub fn new(needs_web_search: bool) -> Self {
        Self { needs_web_search }
    }

    /// Returns the capabilities of the Umans provider.
    pub fn capabilities() -> ProviderCapabilities {
        ProviderCapabilities::umans()
    }

    /// Adapts a canonical request to the Umans provider format.
    ///
    /// This injects reasoning_effort and websearch parameters into the request
    /// based on the model configuration.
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

            // Inject reasoning_effort
            if let Some(effort) = &cfg.reasoning_effort {
                obj.insert(
                    "reasoning_effort".to_string(),
                    Value::String(effort.clone()),
                );
            }

            // Inject websearch_provider as a parameter (not just a header)
            if self.needs_web_search
                && let Some(websearch) = &cfg.websearch_provider
            {
                obj.insert(
                    "websearch_provider".to_string(),
                    Value::String(websearch.clone()),
                );
            }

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

    /// Parses an Umans provider response.
    ///
    /// Umans returns standard OpenAI-compatible responses, so no
    /// transformation is needed.
    pub fn parse_response(&self, raw: Value) -> Value {
        raw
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
                content: "Search the web for Rust async patterns".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        }
    }

    fn make_model_config() -> ModelConfig {
        serde_yaml::from_str(
            r#"
upstream_model: "umans-kimi-k2.7"
reasoning_effort: "high"
websearch_provider: "exa"
max_completion_tokens: 32000
"#,
        )
        .unwrap()
    }

    #[test]
    fn capabilities_are_correct() {
        let caps = UmansAdapter::capabilities();
        assert!(caps.supports_reasoning_effort);
        assert!(caps.supports_web_search);
        assert!(caps.supports_custom_headers);
    }

    #[test]
    fn adapt_request_injects_reasoning_effort() {
        let adapter = UmansAdapter::new(false);
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["model"], "umans-kimi-k2.7");
        assert_eq!(adapted["reasoning_effort"], "high");
    }

    #[test]
    fn adapt_request_injects_websearch_when_needed() {
        let adapter = UmansAdapter::new(true);
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["websearch_provider"], "exa");
    }

    #[test]
    fn adapt_request_does_not_inject_websearch_when_not_needed() {
        let adapter = UmansAdapter::new(false);
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert!(adapted.get("websearch_provider").is_none());
    }

    #[test]
    fn adapt_request_applies_max_completion_tokens() {
        let adapter = UmansAdapter::new(false);
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["max_completion_tokens"], 32000);
        assert!(adapted.get("max_tokens").is_none());
    }

    #[test]
    fn adapt_request_without_model_config() {
        let adapter = UmansAdapter::new(false);
        let canonical = make_canonical();
        let adapted = adapter.adapt_request(&canonical, None);

        assert_eq!(adapted["model"], "brainiak/home_app/debug");
    }

    #[test]
    fn parse_response_is_noop() {
        let adapter = UmansAdapter::new(false);
        let response = serde_json::json!({"choices": [{"message": {"content": "Hi"}}]});
        assert_eq!(adapter.parse_response(response.clone()), response);
    }
}
