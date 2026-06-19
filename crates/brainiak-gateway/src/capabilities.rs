//! Provider capabilities — declares what each provider supports.
//!
//! Each provider adapter declares its capabilities so the gateway knows
//! which features can be used (streaming, tools, JSON schema, reasoning
//! effort, web search, prompt cache, provider routing, custom headers).

use serde::{Deserialize, Serialize};

/// Capabilities that a provider supports.
///
/// These are declared per-provider and determine which features the
/// gateway can use when forwarding requests.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderCapabilities {
    /// Whether the provider supports SSE streaming responses.
    pub supports_streaming: bool,
    /// Whether the provider supports tool/function calling.
    pub supports_tools: bool,
    /// Whether the provider supports JSON schema response format.
    pub supports_json_schema: bool,
    /// Whether the provider supports reasoning effort parameter (e.g. o1-style).
    pub supports_reasoning_effort: bool,
    /// Whether the provider supports web search integration.
    pub supports_web_search: bool,
    /// Whether the provider supports prompt caching.
    pub supports_prompt_cache: bool,
    /// Whether the provider supports provider-specific routing headers.
    pub supports_provider_routing: bool,
    /// Whether the provider accepts custom headers.
    pub supports_custom_headers: bool,
}

impl ProviderCapabilities {
    /// Returns the capabilities for an OpenAI-compatible provider.
    pub fn openai_compatible() -> Self {
        Self {
            supports_streaming: true,
            supports_tools: true,
            supports_json_schema: true,
            supports_reasoning_effort: false,
            supports_web_search: false,
            supports_prompt_cache: false,
            supports_provider_routing: false,
            supports_custom_headers: true,
        }
    }

    /// Returns the capabilities for the Umans provider.
    pub fn umans() -> Self {
        Self {
            supports_streaming: true,
            supports_tools: true,
            supports_json_schema: true,
            supports_reasoning_effort: true,
            supports_web_search: true,
            supports_prompt_cache: false,
            supports_provider_routing: false,
            supports_custom_headers: true,
        }
    }

    /// Returns the capabilities for the OpenRouter provider.
    pub fn openrouter() -> Self {
        Self {
            supports_streaming: true,
            supports_tools: true,
            supports_json_schema: true,
            supports_reasoning_effort: false,
            supports_web_search: false,
            supports_prompt_cache: false,
            supports_provider_routing: true,
            supports_custom_headers: true,
        }
    }

    /// Returns the capabilities for the Anthropic provider.
    pub fn anthropic() -> Self {
        Self {
            supports_streaming: true,
            supports_tools: true,
            supports_json_schema: false,
            supports_reasoning_effort: true,
            supports_web_search: false,
            supports_prompt_cache: true,
            supports_custom_headers: true,
            supports_provider_routing: false,
        }
    }

    /// Returns the capabilities for a local model provider (e.g. Ollama).
    pub fn local() -> Self {
        Self {
            supports_streaming: true,
            supports_tools: true,
            supports_json_schema: false,
            supports_reasoning_effort: false,
            supports_web_search: false,
            supports_prompt_cache: false,
            supports_provider_routing: false,
            supports_custom_headers: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_compatible_capabilities() {
        let caps = ProviderCapabilities::openai_compatible();
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(caps.supports_json_schema);
        assert!(!caps.supports_reasoning_effort);
        assert!(!caps.supports_web_search);
    }

    #[test]
    fn umans_capabilities() {
        let caps = ProviderCapabilities::umans();
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(caps.supports_reasoning_effort);
        assert!(caps.supports_web_search);
        assert!(caps.supports_custom_headers);
    }

    #[test]
    fn openrouter_capabilities() {
        let caps = ProviderCapabilities::openrouter();
        assert!(caps.supports_streaming);
        assert!(caps.supports_provider_routing);
        assert!(caps.supports_custom_headers);
    }

    #[test]
    fn anthropic_capabilities() {
        let caps = ProviderCapabilities::anthropic();
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(caps.supports_prompt_cache);
        assert!(caps.supports_reasoning_effort);
        assert!(!caps.supports_json_schema);
    }

    #[test]
    fn local_capabilities() {
        let caps = ProviderCapabilities::local();
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(!caps.supports_custom_headers);
        assert!(!caps.supports_web_search);
    }
}
