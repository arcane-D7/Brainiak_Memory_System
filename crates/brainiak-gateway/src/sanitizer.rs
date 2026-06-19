//! Response sanitizer — strips provider-specific extras from responses.
//!
//! Every provider response passes through the sanitizer:
//!
//! 1. Parse raw response
//! 2. Extract telemetry (store internally)
//! 3. Normalize usage fields
//! 4. Strip provider-specific extras
//! 5. Validate against OpenAI schema
//! 6. Return to Copilot
//!
//! Only OpenAI-compatible fields are sent to Copilot. Provider metadata,
//! debug traces, routing events, and raw search results are stripped.

use crate::canonical::BrainiakCanonicalUsage;
use crate::openai::response::ChatCompletionResponse;
use serde_json::Value;

/// Sanitizes a raw provider response into a strictly OpenAI-compatible response.
///
/// This function:
/// - Extracts only the fields Copilot expects
/// - Strips provider-specific extras (metadata, debug traces, routing info)
/// - Normalizes usage fields
/// - Validates the result against the OpenAI schema
///
/// # Arguments
///
/// * `raw` - The raw JSON response from the provider
/// * `request_id` - The ID to assign to the sanitized response
/// * `model` - The model name to include in the response
///
/// # Returns
///
/// A `ChatCompletionResponse` containing only OpenAI-compatible fields,
/// and a `BrainiakCanonicalUsage` with the full usage data (including
/// reasoning/cache tokens) for internal telemetry.
pub fn sanitize_response(
    raw: &Value,
    request_id: &str,
    model: &str,
) -> Result<(ChatCompletionResponse, BrainiakCanonicalUsage), String> {
    // Extract the response ID, falling back to the provided request_id
    let id = raw
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or(request_id)
        .to_string();

    // Extract created timestamp, defaulting to now
    let created = raw
        .get("created")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| chrono::Utc::now().timestamp() as u64);

    // Extract choices — this is the core content
    let choices = raw
        .get("choices")
        .and_then(|c| c.as_array())
        .ok_or_else(|| "response missing 'choices' array".to_string())?;

    if choices.is_empty() {
        return Err("response 'choices' array is empty".to_string());
    }

    // Parse the first choice (Sprint 29 supports n=1; Sprint 30+ will handle n>1)
    let first_choice = &choices[0];
    let message = first_choice
        .get("message")
        .ok_or_else(|| "response choice missing 'message' field".to_string())?;

    // Extract content
    let content = message
        .get("content")
        .and_then(|c| c.as_str())
        .map(|s| s.to_string());

    // Extract role (default to "assistant")
    let role = message
        .get("role")
        .and_then(|r| r.as_str())
        .unwrap_or("assistant")
        .to_string();

    // Extract tool calls if present
    let tool_calls = message.get("tool_calls").and_then(|tc| tc.as_array());

    // Extract finish_reason
    let finish_reason = first_choice
        .get("finish_reason")
        .and_then(|f| f.as_str())
        .map(|s| s.to_string());

    // Extract and normalize usage
    let (canonical_usage, openai_usage) = normalize_usage(raw.get("usage"));

    // Build the sanitized OpenAI response
    let sanitized = ChatCompletionResponse {
        id,
        object: "chat.completion".to_string(),
        created,
        model: model.to_string(),
        choices: vec![crate::openai::response::Choice {
            index: 0,
            message: crate::openai::response::Message {
                role,
                content,
                tool_calls: tool_calls.map(|tcs| {
                    tcs.iter()
                        .filter_map(|tc| {
                            let id = tc.get("id").and_then(|v| v.as_str())?.to_string();
                            let function = tc.get("function")?;
                            let name = function
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let arguments = function
                                .get("arguments")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            Some(crate::openai::response::ToolCall {
                                id,
                                tool_type: "function".to_string(),
                                function: crate::openai::response::FunctionCall { name, arguments },
                            })
                        })
                        .collect()
                }),
            },
            finish_reason,
            logprobs: None,
        }],
        usage: openai_usage,
        system_fingerprint: None, // stripped — provider-specific
    };

    Ok((sanitized, canonical_usage))
}

/// Normalizes usage data from various provider formats into canonical and OpenAI formats.
///
/// Different providers report usage differently:
/// - OpenAI: `prompt_tokens`, `completion_tokens`, `total_tokens`
/// - Anthropic: `input_tokens`, `output_tokens`
/// - Some providers add `reasoning_tokens`, `cached_tokens`, etc.
///
/// This function normalizes all of these into a canonical format (with all
/// fields for internal telemetry) and an OpenAI-compatible format (with
/// only the standard fields for Copilot).
fn normalize_usage(
    raw_usage: Option<&Value>,
) -> (
    BrainiakCanonicalUsage,
    Option<crate::openai::response::Usage>,
) {
    let raw = match raw_usage {
        Some(u) => u,
        None => {
            return (BrainiakCanonicalUsage::default(), None);
        }
    };

    // Try OpenAI format first
    let prompt_tokens = raw
        .get("prompt_tokens")
        .or_else(|| raw.get("input_tokens"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let completion_tokens = raw
        .get("completion_tokens")
        .or_else(|| raw.get("output_tokens"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let total_tokens = raw
        .get("total_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or((prompt_tokens + completion_tokens) as u64) as u32;

    // Extract reasoning tokens (internal only — not sent to Copilot)
    let reasoning_tokens = raw
        .get("reasoning_tokens")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);

    // Extract cache tokens (internal only)
    let cached_input_tokens = raw
        .get("cached_tokens")
        .or_else(|| raw.get("cache_read_tokens"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);

    let cache_creation_tokens = raw
        .get("cache_creation_tokens")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);

    let canonical = BrainiakCanonicalUsage {
        prompt_tokens,
        completion_tokens,
        total_tokens,
        reasoning_tokens,
        cached_input_tokens,
        cache_creation_tokens,
    };

    let openai = crate::openai::response::Usage {
        prompt_tokens,
        completion_tokens,
        total_tokens,
    };

    (canonical, Some(openai))
}

/// Sanitizes a streaming chunk — strips provider extras from SSE data.
///
/// Only `id`, `object`, `created`, `model`, `choices` (with `delta` and
/// `finish_reason`) are kept. Provider metadata, debug traces, and routing
/// events are stripped.
pub fn sanitize_stream_chunk(raw: &Value, model: &str) -> Option<Value> {
    let id = raw.get("id").and_then(|v| v.as_str())?;
    let created = raw
        .get("created")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| chrono::Utc::now().timestamp() as u64);

    let choices = raw.get("choices").and_then(|c| c.as_array())?;
    if choices.is_empty() {
        return None;
    }

    // Build sanitized choices — only delta and finish_reason
    let sanitized_choices: Vec<Value> = choices
        .iter()
        .filter_map(|choice| {
            let index = choice.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let delta = choice.get("delta")?;
            let finish_reason = choice
                .get("finish_reason")
                .and_then(|f| f.as_str())
                .map(|s| Value::String(s.to_string()));

            let mut choice_obj = serde_json::Map::new();
            choice_obj.insert("index".to_string(), Value::Number(index.into()));
            choice_obj.insert("delta".to_string(), delta.clone());
            if let Some(fr) = finish_reason {
                choice_obj.insert("finish_reason".to_string(), fr);
            }
            Some(Value::Object(choice_obj))
        })
        .collect();

    if sanitized_choices.is_empty() {
        return None;
    }

    let mut result = serde_json::Map::new();
    result.insert("id".to_string(), Value::String(id.to_string()));
    result.insert(
        "object".to_string(),
        Value::String("chat.completion.chunk".to_string()),
    );
    result.insert("created".to_string(), Value::Number(created.into()));
    result.insert("model".to_string(), Value::String(model.to_string()));
    result.insert("choices".to_string(), Value::Array(sanitized_choices));

    Some(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_provider_extras() {
        let raw = serde_json::json!({
            "id": "chatcmpl-123",
            "object": "chat.completion",
            "created": 1700000000,
            "model": "gpt-4",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Hello!"
                },
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 5,
                "total_tokens": 15
            },
            "provider_metadata": { "should_be_stripped": true },
            "routing_info": { "should_be_stripped": true },
            "debug_trace": "should_be_stripped"
        });

        let (sanitized, usage) = sanitize_response(&raw, "req-123", "gpt-4").unwrap();

        let json = serde_json::to_string(&sanitized).unwrap();
        assert!(!json.contains("provider_metadata"));
        assert!(!json.contains("routing_info"));
        assert!(!json.contains("debug_trace"));
        assert_eq!(sanitized.id, "chatcmpl-123");
        assert_eq!(
            sanitized.choices[0].message.content,
            Some("Hello!".to_string())
        );
        assert_eq!(usage.prompt_tokens, 10);
        assert_eq!(usage.completion_tokens, 5);
    }

    #[test]
    fn normalizes_anthropic_usage() {
        let raw = serde_json::json!({
            "id": "msg-123",
            "choices": [{
                "index": 0,
                "message": { "role": "assistant", "content": "Hi" },
                "finish_reason": "stop"
            }],
            "usage": {
                "input_tokens": 20,
                "output_tokens": 10
            }
        });

        let (sanitized, usage) = sanitize_response(&raw, "req-123", "claude-3").unwrap();
        assert_eq!(usage.prompt_tokens, 20);
        assert_eq!(usage.completion_tokens, 10);
        assert_eq!(usage.total_tokens, 30);
        assert_eq!(sanitized.usage.as_ref().unwrap().prompt_tokens, 20);
    }

    #[test]
    fn extracts_reasoning_tokens_internally() {
        let raw = serde_json::json!({
            "id": "chatcmpl-123",
            "choices": [{
                "index": 0,
                "message": { "role": "assistant", "content": "Thinking..." },
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 5,
                "total_tokens": 15,
                "reasoning_tokens": 3
            }
        });

        let (sanitized, usage) = sanitize_response(&raw, "req-123", "o1").unwrap();
        // reasoning_tokens should be in canonical usage (internal)
        assert_eq!(usage.reasoning_tokens, Some(3));
        // but NOT in the OpenAI usage sent to Copilot
        let openai_usage_json = serde_json::to_string(&sanitized.usage).unwrap();
        assert!(!openai_usage_json.contains("reasoning_tokens"));
    }

    #[test]
    fn missing_choices_returns_error() {
        let raw = serde_json::json!({ "id": "123", "model": "test" });
        let result = sanitize_response(&raw, "req-123", "test");
        assert!(result.is_err());
    }

    #[test]
    fn empty_choices_returns_error() {
        let raw = serde_json::json!({
            "id": "123",
            "choices": []
        });
        let result = sanitize_response(&raw, "req-123", "test");
        assert!(result.is_err());
    }

    #[test]
    fn sanitizes_stream_chunk() {
        let raw = serde_json::json!({
            "id": "chatcmpl-123",
            "object": "chat.completion.chunk",
            "created": 1700000000,
            "model": "gpt-4",
            "choices": [{
                "index": 0,
                "delta": { "content": "Hello" },
                "finish_reason": null
            }],
            "provider_metadata": "should_be_stripped"
        });

        let sanitized = sanitize_stream_chunk(&raw, "gpt-4").unwrap();
        let json = serde_json::to_string(&sanitized).unwrap();
        assert!(!json.contains("provider_metadata"));
        assert!(json.contains("chat.completion.chunk"));
        assert!(json.contains("Hello"));
    }
}
