//! Anthropic provider adapter.
//!
//! Anthropic uses a different API format than OpenAI:
//! - `messages` instead of `messages` (same name, different structure)
//! - `max_tokens` is required (not optional)
//! - `system` is a top-level parameter, not a message role
//! - Tool format differs (uses `input_schema` instead of `parameters`)
//! - Supports prompt caching via `cache_control`
//!
//! This adapter converts the canonical (OpenAI-compatible) format to/from
//! the Anthropic format.

use crate::canonical::BrainiakCanonicalRequest;
use crate::capabilities::ProviderCapabilities;
use crate::config::ModelConfig;
use serde_json::{Map, Value};

/// The Anthropic provider adapter.
pub struct AnthropicAdapter;

impl AnthropicAdapter {
    /// Creates a new Anthropic adapter.
    pub fn new() -> Self {
        Self
    }

    /// Returns the capabilities of the Anthropic provider.
    pub fn capabilities() -> ProviderCapabilities {
        ProviderCapabilities::anthropic()
    }

    /// Adapts a canonical request to the Anthropic provider format.
    ///
    /// This converts:
    /// - Extracts `system` messages to a top-level `system` parameter
    /// - Converts tool definitions from OpenAI format to Anthropic format
    /// - Ensures `max_tokens` is set (required by Anthropic)
    pub fn adapt_request(
        &self,
        canonical: &BrainiakCanonicalRequest,
        model_config: Option<&ModelConfig>,
    ) -> Value {
        let mut request = Map::new();

        // Set the model
        let model = model_config
            .map(|c| c.upstream_model.clone())
            .unwrap_or_else(|| canonical.model.clone());
        request.insert("model".to_string(), Value::String(model));

        // Extract system messages to a top-level `system` parameter
        let system_messages: Vec<&crate::canonical::BrainiakCanonicalMessage> = canonical
            .messages
            .iter()
            .filter(|m| m.role == "system")
            .collect();

        if !system_messages.is_empty() {
            let system_text = system_messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            request.insert("system".to_string(), Value::String(system_text));
        }

        // Convert non-system messages to Anthropic format
        let messages: Vec<Value> = canonical
            .messages
            .iter()
            .filter(|m| m.role != "system")
            .map(|m| {
                serde_json::json!({
                    "role": if m.role == "assistant" { "assistant" } else { "user" },
                    "content": m.content
                })
            })
            .collect();
        request.insert("messages".to_string(), Value::Array(messages));

        // Set max_tokens (required by Anthropic)
        let max_tokens = model_config
            .and_then(|c| c.max_completion_tokens)
            .or(canonical.max_completion_tokens)
            .or(canonical.max_tokens)
            .unwrap_or(4096);
        request.insert("max_tokens".to_string(), Value::Number(max_tokens.into()));

        // Convert temperature if present
        if let Some(temp) = canonical.temperature {
            request.insert(
                "temperature".to_string(),
                serde_json::Number::from_f64(temp as f64)
                    .map(Value::Number)
                    .unwrap_or(Value::Null),
            );
        }

        // Convert tools to Anthropic format
        if let Some(tools) = &canonical.tools {
            let anthropic_tools: Vec<Value> = tools
                .iter()
                .map(|t| {
                    serde_json::json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.parameters
                    })
                })
                .collect();
            request.insert("tools".to_string(), Value::Array(anthropic_tools));
        }

        // Set stream flag
        if canonical.stream {
            request.insert("stream".to_string(), Value::Bool(true));
        }

        Value::Object(request)
    }

    /// Parses an Anthropic provider response into a standard format.
    ///
    /// Anthropic responses have a different structure:
    /// - `content` is an array of content blocks (text, tool_use)
    /// - `usage` uses `input_tokens` / `output_tokens` instead of `prompt_tokens` / `completion_tokens`
    pub fn parse_response(&self, raw: Value) -> Value {
        let mut result = Map::new();

        // Copy ID if present
        if let Some(id) = raw.get("id") {
            result.insert("id".to_string(), id.clone());
        }

        // Set object type
        result.insert(
            "object".to_string(),
            Value::String("chat.completion".to_string()),
        );

        // Set created timestamp
        result.insert(
            "created".to_string(),
            Value::Number(chrono::Utc::now().timestamp().into()),
        );

        // Set model
        if let Some(model) = raw.get("model") {
            result.insert("model".to_string(), model.clone());
        }

        // Convert content blocks to a message
        let mut text_content = String::new();
        let mut tool_calls: Vec<Value> = Vec::new();

        if let Some(content) = raw.get("content").and_then(|c| c.as_array()) {
            for block in content {
                if let Some(block_type) = block.get("type").and_then(|t| t.as_str()) {
                    match block_type {
                        "text" => {
                            if let Some(text) = block.get("text").and_then(|t| t.as_str()) {
                                text_content.push_str(text);
                            }
                        }
                        "tool_use" => {
                            let id = block.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            let name = block.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            let input = block.get("input").cloned().unwrap_or(Value::Null);
                            tool_calls.push(serde_json::json!({
                                "id": id,
                                "type": "function",
                                "function": {
                                    "name": name,
                                    "arguments": serde_json::to_string(&input).unwrap_or_default()
                                }
                            }));
                        }
                        _ => {}
                    }
                }
            }
        }

        let message = if tool_calls.is_empty() {
            serde_json::json!({
                "role": "assistant",
                "content": text_content
            })
        } else {
            serde_json::json!({
                "role": "assistant",
                "content": text_content,
                "tool_calls": tool_calls
            })
        };

        // Convert finish_reason
        let finish_reason = raw
            .get("stop_reason")
            .and_then(|s| s.as_str())
            .map(|s| match s {
                "end_turn" => "stop",
                "tool_use" => "tool_calls",
                "max_tokens" => "length",
                _ => "stop",
            })
            .unwrap_or("stop");

        result.insert(
            "choices".to_string(),
            Value::Array(vec![serde_json::json!({
                "index": 0,
                "message": message,
                "finish_reason": finish_reason
            })]),
        );

        // Convert usage
        if let Some(usage) = raw.get("usage") {
            let prompt_tokens = usage
                .get("input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let completion_tokens = usage
                .get("output_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            result.insert(
                "usage".to_string(),
                serde_json::json!({
                    "prompt_tokens": prompt_tokens,
                    "completion_tokens": completion_tokens,
                    "total_tokens": prompt_tokens + completion_tokens
                }),
            );
        }

        Value::Object(result)
    }
}

impl Default for AnthropicAdapter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::{BrainiakCanonicalMessage, BrainiakCanonicalTool};

    fn make_canonical() -> BrainiakCanonicalRequest {
        BrainiakCanonicalRequest {
            model: "brainiak/research/opus".to_string(),
            messages: vec![
                BrainiakCanonicalMessage {
                    role: "system".to_string(),
                    content: "You are a helpful assistant.".to_string(),
                    ..Default::default()
                },
                BrainiakCanonicalMessage {
                    role: "user".to_string(),
                    content: "Hello".to_string(),
                    ..Default::default()
                },
            ],
            stream: false,
            ..Default::default()
        }
    }

    fn make_model_config() -> ModelConfig {
        serde_yaml::from_str(
            r#"
upstream_model: "claude-opus-4-8"
max_completion_tokens: 16000
"#,
        )
        .unwrap()
    }

    #[test]
    fn capabilities_are_correct() {
        let caps = AnthropicAdapter::capabilities();
        assert!(caps.supports_prompt_cache);
        assert!(caps.supports_reasoning_effort);
        assert!(!caps.supports_json_schema);
    }

    #[test]
    fn adapt_request_extracts_system_message() {
        let adapter = AnthropicAdapter::new();
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["model"], "claude-opus-4-8");
        assert_eq!(adapted["system"], "You are a helpful assistant.");
        // System message should not be in the messages array
        let messages = adapted["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
    }

    #[test]
    fn adapt_request_sets_max_tokens() {
        let adapter = AnthropicAdapter::new();
        let canonical = make_canonical();
        let model_cfg = make_model_config();
        let adapted = adapter.adapt_request(&canonical, Some(&model_cfg));

        assert_eq!(adapted["max_tokens"], 16000);
    }

    #[test]
    fn adapt_request_converts_tools() {
        let adapter = AnthropicAdapter::new();
        let mut canonical = make_canonical();
        canonical.tools = Some(vec![BrainiakCanonicalTool {
            name: "get_weather".to_string(),
            description: "Get weather".to_string(),
            parameters: serde_json::json!({"type": "object"}),
        }]);
        let adapted = adapter.adapt_request(&canonical, None);

        let tools = adapted["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "get_weather");
        assert!(tools[0].get("input_schema").is_some());
    }

    #[test]
    fn parse_response_converts_text_content() {
        let adapter = AnthropicAdapter::new();
        let raw = serde_json::json!({
            "id": "msg_123",
            "model": "claude-opus-4-8",
            "content": [{"type": "text", "text": "Hello!"}],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 10, "output_tokens": 5}
        });
        let parsed = adapter.parse_response(raw);

        assert_eq!(parsed["id"], "msg_123");
        assert_eq!(parsed["choices"][0]["message"]["content"], "Hello!");
        assert_eq!(parsed["choices"][0]["finish_reason"], "stop");
        assert_eq!(parsed["usage"]["prompt_tokens"], 10);
        assert_eq!(parsed["usage"]["completion_tokens"], 5);
        assert_eq!(parsed["usage"]["total_tokens"], 15);
    }

    #[test]
    fn parse_response_converts_tool_use() {
        let adapter = AnthropicAdapter::new();
        let raw = serde_json::json!({
            "id": "msg_456",
            "model": "claude-opus-4-8",
            "content": [{
                "type": "tool_use",
                "id": "toolu_123",
                "name": "get_weather",
                "input": {"city": "London"}
            }],
            "stop_reason": "tool_use",
            "usage": {"input_tokens": 10, "output_tokens": 5}
        });
        let parsed = adapter.parse_response(raw);

        let tool_calls = parsed["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap();
        assert_eq!(tool_calls.len(), 1);
        assert_eq!(tool_calls[0]["function"]["name"], "get_weather");
        assert_eq!(parsed["choices"][0]["finish_reason"], "tool_calls");
    }
}
