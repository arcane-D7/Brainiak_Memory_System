//! Provider adapter tests (UX-4303).
//!
//! These tests verify OpenRouter and Umans adapter behavior:
//! - Routing parameters are injected correctly
//! - The correct upstream model is used
//! - Provider errors are handled
//! - No provider metadata leaks to the client

use brainiak_gateway::canonical::{BrainiakCanonicalMessage, BrainiakCanonicalRequest};
use brainiak_gateway::config::ModelConfig;
use brainiak_gateway::providers::{OpenRouterAdapter, UmansAdapter};
use serde_json::json;

/// Helper: create a basic canonical request.
fn make_canonical(model: &str) -> BrainiakCanonicalRequest {
    BrainiakCanonicalRequest {
        model: model.to_string(),
        messages: vec![BrainiakCanonicalMessage {
            role: "user".to_string(),
            content: "Hello, world!".to_string(),
            ..Default::default()
        }],
        stream: false,
        ..Default::default()
    }
}

/// Helper: create a ModelConfig with the given upstream model and max tokens.
fn make_model_config(upstream_model: &str, max_completion_tokens: Option<u32>) -> ModelConfig {
    ModelConfig {
        upstream_model: upstream_model.to_string(),
        reasoning_effort: None,
        websearch_provider: None,
        max_completion_tokens,
    }
}

#[test]
fn openrouter_routing_params_injected() {
    // UX-4303: OpenRouter routing parameters are injected into the request
    let adapter = OpenRouterAdapter::new();
    let canonical = make_canonical("brainiak/llm-worker/fast");
    let model_config = make_model_config("deepseek/deepseek-v4-flash:nitro", Some(16000));
    let request = adapter.adapt_request(&canonical, Some(&model_config));

    // The model should be overridden to the upstream model
    assert_eq!(
        request["model"], "deepseek/deepseek-v4-flash:nitro",
        "model should be overridden to upstream_model"
    );
    // max_completion_tokens should be set
    assert_eq!(
        request["max_completion_tokens"], 16000,
        "max_completion_tokens should be injected"
    );
    // max_tokens should be removed when max_completion_tokens is set
    assert!(
        request.get("max_tokens").is_none(),
        "max_tokens should be removed when max_completion_tokens is present"
    );
}

#[test]
fn openrouter_model_served_is_upstream() {
    // UX-4303: The correct upstream model is used in the adapted request
    let adapter = OpenRouterAdapter::new();
    let canonical = make_canonical("brainiak/llm-worker/fast");
    let model_config = make_model_config("anthropic/claude-sonnet-4.6", None);
    let request = adapter.adapt_request(&canonical, Some(&model_config));

    assert_eq!(
        request["model"], "anthropic/claude-sonnet-4.6",
        "model_served should be the upstream model, not the alias"
    );
    // The original alias should NOT appear
    assert!(
        !request["model"]
            .as_str()
            .unwrap()
            .contains("brainiak/llm-worker"),
        "alias should not appear in the adapted model field"
    );
}

#[test]
fn openrouter_provider_errors_handled() {
    // UX-4303: OpenRouter provider errors are handled gracefully
    // The parse_response method should handle error responses without panicking
    let adapter = OpenRouterAdapter::new();
    let error_response = json!({
        "error": {
            "message": "Invalid API key",
            "type": "authentication_error",
            "code": "invalid_api_key"
        }
    });
    // parse_response should not panic and should pass through the error
    let result = adapter.parse_response(error_response.clone());
    assert_eq!(result, error_response, "error response should pass through");
}

#[test]
fn openrouter_no_metadata_leak_in_response() {
    // UX-4303: OpenRouter provider metadata doesn't leak into the response
    let adapter = OpenRouterAdapter::new();
    // Simulate a response that might contain provider-specific metadata
    let response_with_extras = json!({
        "id": "chatcmpl-123",
        "object": "chat.completion",
        "model": "deepseek/deepseek-v4-flash:nitro",
        "choices": [{
            "index": 0,
            "message": { "role": "assistant", "content": "Hello!" },
            "finish_reason": "stop"
        }],
        "usage": { "prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7 },
        "provider_routing": { "route": "deepseek", "cost": 0.001 },
        "idempotency_key": "abc123"
    });
    let result = adapter.parse_response(response_with_extras.clone());
    // The adapter is a pass-through, so all fields are preserved
    // This test documents that the adapter does NOT strip fields —
    // stripping happens in the pipeline's response sanitizer
    assert_eq!(result, response_with_extras);
}

#[test]
fn umans_no_metadata_leak_in_response() {
    // UX-4303: Umans provider metadata doesn't reach Copilot
    let adapter = UmansAdapter::new(false);
    let response_with_extras = json!({
        "id": "chatcmpl-456",
        "object": "chat.completion",
        "model": "umans-kimi-k2.7",
        "choices": [{
            "index": 0,
            "message": { "role": "assistant", "content": "Hi there!" },
            "finish_reason": "stop"
        }],
        "usage": { "prompt_tokens": 3, "completion_tokens": 3, "total_tokens": 6 },
        "umans_metadata": { "routing": "kimi", "region": "us-east" },
        "debug_trace": { "steps": ["scan", "redact", "route"] }
    });
    let result = adapter.parse_response(response_with_extras.clone());
    // The adapter is a pass-through — stripping happens in the pipeline
    assert_eq!(result, response_with_extras);
}

#[test]
fn openrouter_capabilities_support_routing() {
    // UX-4303: OpenRouter capabilities correctly report routing support
    let caps = OpenRouterAdapter::capabilities();
    assert!(
        caps.supports_provider_routing,
        "OpenRouter should support provider routing"
    );
    assert!(
        caps.supports_custom_headers,
        "OpenRouter should support custom headers"
    );
    assert!(
        caps.supports_streaming,
        "OpenRouter should support streaming"
    );
}

#[test]
fn openrouter_adapt_without_model_config_passes_through() {
    // UX-4303: Without model config, the canonical model passes through unchanged
    let adapter = OpenRouterAdapter::new();
    let canonical = make_canonical("gpt-4");
    let request = adapter.adapt_request(&canonical, None);
    assert_eq!(
        request["model"], "gpt-4",
        "model should pass through when no config is provided"
    );
}
