//! Canonical internal types for the Brainiak Gateway.
//!
//! These types provide a clean separation between the OpenAI-compatible
//! format that Copilot uses and the provider-specific formats. The flow is:
//!
//! ```text
//! Copilot OpenAI Request
//!   -> BrainiakCanonicalRequest
//!   -> ProviderAdapterRequest
//!   -> ProviderResponse
//!   -> BrainiakCanonicalResponse
//!   -> Copilot OpenAI Response
//! ```
//!
//! Internal data (latency, TTFT, tokens/s, provider metadata, routing info,
//! redaction events) is stored in `BrainiakTelemetry` but never sent to Copilot.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A canonical message — the internal representation of a chat message.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakCanonicalMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A canonical tool definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainiakCanonicalTool {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// The canonical request — the internal representation of a chat request.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakCanonicalRequest {
    pub model: String,
    pub messages: Vec<BrainiakCanonicalMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_completion_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<BrainiakCanonicalTool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    pub stream: bool,
    /// The original model alias requested by Copilot (before resolution).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_model: Option<String>,
    /// The workspace ID resolved from the model alias (Sprint 32).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

/// The canonical response — the internal representation of a chat response.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakCanonicalResponse {
    pub content: Option<String>,
    pub tool_calls: Vec<BrainiakCanonicalToolCall>,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<BrainiakCanonicalUsage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
}

/// A tool call in the canonical response.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakCanonicalToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// Canonical token usage — normalized across providers.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakCanonicalUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    /// Reasoning tokens (e.g. from o1-style models) — stored internally,
    /// not sent to Copilot in the standard `usage` object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u32>,
    /// Cached input tokens — stored internally, not sent to Copilot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_input_tokens: Option<u32>,
    /// Cache creation tokens — stored internally, not sent to Copilot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_creation_tokens: Option<u32>,
}

/// Telemetry data captured per request.
///
/// This data is stored internally for observability but NEVER sent to Copilot.
/// Only the standard `usage` fields are included in the response.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakTelemetry {
    pub request_id: String,
    pub conversation_id: Option<String>,
    pub workspace_id: Option<String>,
    pub provider: String,
    pub model_requested: String,
    pub model_served: String,
    pub status_code: u16,
    /// Time to first token (milliseconds) — for streaming.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttft_ms: Option<u64>,
    /// Total latency (milliseconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_latency_ms: Option<u64>,
    pub input_tokens: u32,
    pub output_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<f64>,
    pub retry_count: u32,
    pub rate_limit_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub websearch_provider: Option<String>,
    pub websearch_used: bool,
    pub context_tokens_injected: u32,
    pub skills_injected: u32,
    pub tools_injected: u32,
    pub secrets_redacted: u32,
    pub timestamp: DateTime<Utc>,
}

/// A policy event — stored internally for audit, never sent to Copilot.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrainiakPolicyEvent {
    pub request_id: String,
    pub timestamp: DateTime<Utc>,
    pub workspace_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub secrets_detected: u32,
    pub secrets_redacted: u32,
    pub pii_detected: u32,
    pub blocked_items: u32,
    pub rehydrated_items: u32,
    pub policy_decision: String,
    pub reason: String,
}

/// The result of a provider call — contains the canonical response
/// and the telemetry data captured during the call.
#[derive(Debug, Clone, Default)]
pub struct BrainiakProviderResult {
    pub response: BrainiakCanonicalResponse,
    pub telemetry: BrainiakTelemetry,
}

// ---------------------------------------------------------------------------
// Conversion: OpenAI request -> Canonical request
// ---------------------------------------------------------------------------

/// Converts an OpenAI-compatible request into a canonical request.
///
/// This normalizes the Copilot format into the internal canonical format.
/// Unknown fields from the OpenAI request are NOT forwarded at this stage —
/// they are handled by the provider adapter (Sprint 30).
pub fn openai_to_canonical(
    request: &crate::openai::request::ChatCompletionRequest,
) -> BrainiakCanonicalRequest {
    let messages = request
        .messages
        .iter()
        .map(|m| {
            let content = match &m.content {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => String::new(),
            };
            BrainiakCanonicalMessage {
                role: m.role.clone(),
                content,
                tool_call_id: m.tool_call_id.clone(),
                tool_calls: m.tool_calls.clone(),
                name: m.name.clone(),
            }
        })
        .collect();

    let tools = request.tools.as_ref().map(|tools| {
        tools
            .iter()
            .map(|t| BrainiakCanonicalTool {
                name: t.function.name.clone(),
                description: t.function.description.clone().unwrap_or_default(),
                parameters: t
                    .function
                    .parameters
                    .clone()
                    .unwrap_or(serde_json::Value::Object(serde_json::Map::new())),
            })
            .collect()
    });

    let tool_choice = request.tool_choice.as_ref().and_then(|v| {
        if let serde_json::Value::String(s) = v {
            Some(s.clone())
        } else {
            None
        }
    });

    let response_format = request.response_format.as_ref().and_then(|v| {
        if let serde_json::Value::String(s) = v {
            Some(s.clone())
        } else if let Some(obj) = v.as_object() {
            obj.get("type")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
        } else {
            None
        }
    });

    BrainiakCanonicalRequest {
        model: request.model.clone(),
        messages,
        temperature: request.temperature,
        max_tokens: request.max_tokens,
        max_completion_tokens: request.max_completion_tokens,
        tools,
        tool_choice,
        response_format,
        stream: request.is_streaming(),
        requested_model: Some(request.model.clone()),
        workspace_id: None, // Sprint 32 will resolve this
    }
}

// ---------------------------------------------------------------------------
// Conversion: Canonical response -> OpenAI response
// ---------------------------------------------------------------------------

/// Converts a canonical response into an OpenAI-compatible response.
///
/// Only standard OpenAI fields are included — telemetry and internal data
/// are stripped by the sanitizer before this conversion.
pub fn canonical_to_openai(
    canonical: &BrainiakCanonicalResponse,
    request_id: &str,
    created: u64,
) -> crate::openai::response::ChatCompletionResponse {
    use crate::openai::response::*;

    let message = Message {
        role: "assistant".to_string(),
        content: canonical.content.clone(),
        tool_calls: if canonical.tool_calls.is_empty() {
            None
        } else {
            Some(
                canonical
                    .tool_calls
                    .iter()
                    .map(|tc| ToolCall {
                        id: tc.id.clone(),
                        tool_type: "function".to_string(),
                        function: FunctionCall {
                            name: tc.name.clone(),
                            arguments: tc.arguments.clone(),
                        },
                    })
                    .collect(),
            )
        },
    };

    let choice = Choice {
        index: 0,
        message,
        finish_reason: canonical.finish_reason.clone(),
        logprobs: None,
    };

    let usage = canonical.usage.as_ref().map(|u| Usage {
        prompt_tokens: u.prompt_tokens,
        completion_tokens: u.completion_tokens,
        total_tokens: u.total_tokens,
    });

    ChatCompletionResponse {
        id: request_id.to_string(),
        object: "chat.completion".to_string(),
        created,
        model: canonical.model.clone(),
        choices: vec![choice],
        usage,
        system_fingerprint: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openai::request::{ChatCompletionRequest, OpenAiMessage};

    #[test]
    fn openai_to_canonical_roundtrip() {
        let openai_req = ChatCompletionRequest {
            model: "test-model".to_string(),
            messages: vec![OpenAiMessage {
                role: "user".to_string(),
                content: Some(serde_json::Value::String("hello".to_string())),
                ..Default::default()
            }],
            temperature: Some(0.7),
            max_tokens: Some(100),
            stream: Some(true),
            ..Default::default()
        };

        let canonical = openai_to_canonical(&openai_req);
        assert_eq!(canonical.model, "test-model");
        assert_eq!(canonical.messages.len(), 1);
        assert_eq!(canonical.messages[0].role, "user");
        assert_eq!(canonical.messages[0].content, "hello");
        assert_eq!(canonical.temperature, Some(0.7));
        assert_eq!(canonical.max_tokens, Some(100));
        assert!(canonical.stream);
    }

    #[test]
    fn canonical_to_openai_strips_telemetry() {
        let canonical = BrainiakCanonicalResponse {
            content: Some("Hello!".to_string()),
            tool_calls: vec![],
            model: "test-model".to_string(),
            usage: Some(BrainiakCanonicalUsage {
                prompt_tokens: 10,
                completion_tokens: 5,
                total_tokens: 15,
                reasoning_tokens: Some(3), // should NOT appear in OpenAI response
                ..Default::default()
            }),
            finish_reason: Some("stop".to_string()),
        };

        let openai_resp = canonical_to_openai(&canonical, "req-123", 1700000000);
        assert_eq!(openai_resp.id, "req-123");
        assert_eq!(openai_resp.object, "chat.completion");
        assert_eq!(openai_resp.model, "test-model");
        assert_eq!(openai_resp.choices.len(), 1);
        assert_eq!(
            openai_resp.choices[0].message.content,
            Some("Hello!".to_string())
        );
        assert_eq!(openai_resp.usage.as_ref().unwrap().prompt_tokens, 10);
        assert_eq!(openai_resp.usage.as_ref().unwrap().completion_tokens, 5);
        // reasoning_tokens should NOT be in the OpenAI usage
        let usage_json = serde_json::to_string(&openai_resp.usage).unwrap();
        assert!(!usage_json.contains("reasoning_tokens"));
    }

    #[test]
    fn tool_calls_converted() {
        let canonical = BrainiakCanonicalResponse {
            content: None,
            tool_calls: vec![BrainiakCanonicalToolCall {
                id: "call_123".to_string(),
                name: "get_weather".to_string(),
                arguments: r#"{"location":"Paris"}"#.to_string(),
            }],
            model: "test-model".to_string(),
            usage: None,
            finish_reason: Some("tool_calls".to_string()),
        };

        let openai_resp = canonical_to_openai(&canonical, "req-456", 1700000000);
        assert_eq!(
            openai_resp.choices[0]
                .message
                .tool_calls
                .as_ref()
                .unwrap()
                .len(),
            1
        );
        let tc = &openai_resp.choices[0].message.tool_calls.as_ref().unwrap()[0];
        assert_eq!(tc.id, "call_123");
        assert_eq!(tc.function.name, "get_weather");
        assert_eq!(tc.function.arguments, r#"{"location":"Paris"}"#);
    }
}
