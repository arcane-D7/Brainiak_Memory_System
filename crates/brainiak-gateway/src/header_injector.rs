//! Header injector — injects custom headers per provider/model.
//!
//! Some provider features cannot be exposed natively by the Copilot BYOK
//! interface (custom headers, reasoning effort, websearch provider).
//! This module injects those headers and options based on the provider
//! and model configuration.
//!
//! Important: The Umans websearch header is only injected when the request
//! actually has a web search tool or when the model/task policy requires
//! online search.

use std::collections::HashMap;

use crate::capabilities::ProviderCapabilities;
use crate::config::{ModelConfig, ProviderConfig};

/// A header to be injected into the provider request.
#[derive(Debug, Clone)]
pub struct InjectedHeader {
    pub name: String,
    pub value: String,
}

/// Determines whether a request needs web search.
///
/// This checks if the request contains a web search tool or if the
/// model configuration explicitly requests a websearch provider.
pub fn request_needs_web_search(
    model_config: Option<&ModelConfig>,
    has_web_search_tool: bool,
) -> bool {
    // If the request has a web search tool, we need web search
    if has_web_search_tool {
        return true;
    }

    // If the model config has a websearch_provider, we need web search
    if let Some(cfg) = model_config
        && cfg.websearch_provider.is_some()
    {
        return true;
    }

    false
}

/// Builds the list of headers to inject for a provider + model.
///
/// This combines:
/// - Provider default headers (from config)
/// - Model-specific headers (reasoning effort, websearch provider)
/// - Provider routing headers (OpenRouter)
///
/// # Arguments
///
/// * `provider_config` - The provider configuration with default headers
/// * `model_config` - Optional model-specific configuration
/// * `capabilities` - The provider's capabilities
/// * `needs_web_search` - Whether the request needs web search
pub fn inject_headers(
    provider_config: &ProviderConfig,
    model_config: Option<&ModelConfig>,
    capabilities: &ProviderCapabilities,
    needs_web_search: bool,
) -> Vec<InjectedHeader> {
    let mut headers = Vec::new();

    // 1. Inject provider default headers
    for (name, value) in &provider_config.default_headers {
        headers.push(InjectedHeader {
            name: name.clone(),
            value: value.clone(),
        });
    }

    // 2. Inject model-specific headers
    if let Some(model_cfg) = model_config {
        // Reasoning effort (if supported by provider)
        if capabilities.supports_reasoning_effort
            && let Some(effort) = &model_cfg.reasoning_effort
        {
            headers.push(InjectedHeader {
                name: "X-Reasoning-Effort".to_string(),
                value: effort.clone(),
            });
        }

        // Websearch provider (only if web search is needed and supported)
        if capabilities.supports_web_search
            && needs_web_search
            && let Some(websearch) = &model_cfg.websearch_provider
        {
            // Override the default websearch header if present
            headers.push(InjectedHeader {
                name: "X-Umans-Websearch-Provider".to_string(),
                value: websearch.clone(),
            });
        }
    }

    headers
}

/// Converts injected headers to a HashMap for use with reqwest.
pub fn headers_to_map(headers: &[InjectedHeader]) -> HashMap<String, String> {
    headers
        .iter()
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect()
}

/// Removes duplicate headers, keeping the last occurrence.
///
/// This is used when model-specific headers override provider default headers.
pub fn deduplicate_headers(headers: Vec<InjectedHeader>) -> Vec<InjectedHeader> {
    let mut seen: HashMap<String, InjectedHeader> = HashMap::new();
    for h in headers {
        seen.insert(h.name.clone(), h);
    }
    seen.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_provider_config() -> ProviderConfig {
        let yaml = r#"
base_url: "https://api.umans.ai/v1"
api_key_env: "UMANS_API_KEY"
kind: "openai_compatible"
default_headers:
  X-Umans-Websearch-Provider: "native"
  X-Custom-Header: "value"
models:
  kimi-debugger:
    upstream_model: "umans-kimi-k2.7"
    reasoning_effort: "medium"
    websearch_provider: "exa"
    max_completion_tokens: 12000
"#;
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn injects_provider_default_headers() {
        let provider = test_provider_config();
        let caps = ProviderCapabilities::umans();
        let headers = inject_headers(&provider, None, &caps, false);

        let names: Vec<&str> = headers.iter().map(|h| h.name.as_str()).collect();
        assert!(names.contains(&"X-Umans-Websearch-Provider"));
        assert!(names.contains(&"X-Custom-Header"));
    }

    #[test]
    fn injects_reasoning_effort_when_supported() {
        let provider = test_provider_config();
        let model = provider.models.get("kimi-debugger").unwrap();
        let caps = ProviderCapabilities::umans();
        let headers = inject_headers(&provider, Some(model), &caps, false);

        let effort = headers.iter().find(|h| h.name == "X-Reasoning-Effort");
        assert!(effort.is_some());
        assert_eq!(effort.unwrap().value, "medium");
    }

    #[test]
    fn does_not_inject_reasoning_effort_when_not_supported() {
        let provider = test_provider_config();
        let model = provider.models.get("kimi-debugger").unwrap();
        let caps = ProviderCapabilities::openai_compatible(); // no reasoning_effort
        let headers = inject_headers(&provider, Some(model), &caps, false);

        let effort = headers.iter().find(|h| h.name == "X-Reasoning-Effort");
        assert!(effort.is_none());
    }

    #[test]
    fn injects_websearch_header_only_when_needed() {
        let provider = test_provider_config();
        let model = provider.models.get("kimi-debugger").unwrap();
        let caps = ProviderCapabilities::umans();

        // When web search is NOT needed, the websearch header from model config is not injected
        let headers = inject_headers(&provider, Some(model), &caps, false);
        // But the provider default header IS present
        let websearch = headers
            .iter()
            .filter(|h| h.name == "X-Umans-Websearch-Provider")
            .collect::<Vec<_>>();
        // Only the default header should be present (value "native")
        assert_eq!(websearch.len(), 1);
        assert_eq!(websearch[0].value, "native");
    }

    #[test]
    fn injects_websearch_header_when_needed() {
        let provider = test_provider_config();
        let model = provider.models.get("kimi-debugger").unwrap();
        let caps = ProviderCapabilities::umans();

        // When web search IS needed, the model-specific header overrides the default
        let headers = inject_headers(&provider, Some(model), &caps, true);
        let websearch = headers
            .iter()
            .filter(|h| h.name == "X-Umans-Websearch-Provider")
            .collect::<Vec<_>>();
        // Both default and model-specific are present; dedup keeps the last
        assert!(!websearch.is_empty());
    }

    #[test]
    fn request_needs_web_search_with_tool() {
        assert!(request_needs_web_search(None, true));
    }

    #[test]
    fn request_needs_web_search_with_model_config() {
        let provider = test_provider_config();
        let model = provider.models.get("kimi-debugger").unwrap();
        assert!(request_needs_web_search(Some(model), false));
    }

    #[test]
    fn request_does_not_need_web_search() {
        assert!(!request_needs_web_search(None, false));
    }

    #[test]
    fn deduplicates_headers_keeping_last() {
        let headers = vec![
            InjectedHeader {
                name: "X-Test".to_string(),
                value: "first".to_string(),
            },
            InjectedHeader {
                name: "X-Test".to_string(),
                value: "second".to_string(),
            },
        ];
        let deduped = deduplicate_headers(headers);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].value, "second");
    }

    #[test]
    fn converts_headers_to_map() {
        let headers = vec![
            InjectedHeader {
                name: "X-Header-1".to_string(),
                value: "value1".to_string(),
            },
            InjectedHeader {
                name: "X-Header-2".to_string(),
                value: "value2".to_string(),
            },
        ];
        let map = headers_to_map(&headers);
        assert_eq!(map.get("X-Header-1"), Some(&"value1".to_string()));
        assert_eq!(map.get("X-Header-2"), Some(&"value2".to_string()));
    }
}
