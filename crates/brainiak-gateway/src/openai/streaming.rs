//! SSE streaming types for OpenAI-compatible responses.
//!
//! The gateway sends streaming responses as Server-Sent Events (SSE) in
//! the format:
//! ```text
//! data: {"id":"...","object":"chat.completion.chunk","choices":[...]}
//!
//! data: [DONE]
//! ```
//!
//! Only OpenAI-compatible fields are sent — no provider-specific extras,
//! no custom events, no debug traces.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A single SSE chunk in the streaming response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatCompletionChunk {
    pub id: String,
    pub object: String,
    pub created: u64,
    pub model: String,
    pub choices: Vec<ChunkChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_fingerprint: Option<String>,
}

/// A choice in a streaming chunk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkChoice {
    pub index: u32,
    pub delta: Delta,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logprobs: Option<Value>,
}

/// A delta (incremental update) in a streaming chunk.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Delta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<DeltaToolCall>>,
}

/// A tool call delta in a streaming chunk.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeltaToolCall {
    pub index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub tool_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<DeltaFunction>,
}

/// A function call delta in a streaming chunk.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeltaFunction {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<String>,
}

/// The SSE terminator sent at the end of a stream.
pub const SSE_DONE: &str = "data: [DONE]\n\n";

/// Formats a chunk as an SSE `data:` line.
///
/// Returns `data: {json}\n\n` — the standard SSE format.
pub fn format_sse_chunk(chunk: &ChatCompletionChunk) -> String {
    let json = serde_json::to_string(chunk).unwrap_or_else(|_| "{}".to_string());
    format!("data: {json}\n\n")
}

// ---------------------------------------------------------------------------
// Tool Call Accumulator (UX-4106)
// ---------------------------------------------------------------------------

/// An accumulated tool call — built from streaming deltas.
#[derive(Debug, Clone, Default)]
struct AccumulatedToolCall {
    /// The tool call ID (set on first delta, never changes).
    id: Option<String>,
    /// The function name (set on first delta, never changes).
    name: Option<String>,
    /// The accumulated arguments string (concatenated across deltas).
    arguments: String,
}

/// Accumulates streaming tool call deltas into complete tool calls.
///
/// When a provider streams tool calls, the arguments come as partial JSON
/// strings across multiple chunks. This accumulator collects them by index
/// and produces complete tool calls when the stream ends.
///
/// # Example
///
/// ```ignore
/// use crate::openai::streaming::{ToolCallAccumulator, ChatCompletionChunk, ChunkChoice, Delta, DeltaToolCall, DeltaFunction};
///
/// let mut acc = ToolCallAccumulator::new();
///
/// // Chunk 1: first delta with id and name
/// acc.process_chunk(&ChatCompletionChunk {
///     id: "chatcmpl-1".to_string(),
///     object: "chat.completion.chunk".to_string(),
///     created: 0,
///     model: "test".to_string(),
///     choices: vec![ChunkChoice {
///         index: 0,
///         delta: Delta {
///             tool_calls: Some(vec![DeltaToolCall {
///                 index: 0,
///                 id: Some("call_abc".to_string()),
///                 tool_type: Some("function".to_string()),
///                 function: Some(DeltaFunction {
///                     name: Some("read_file".to_string()),
///                     arguments: Some("{\"path\":".to_string()),
///                 }),
///             }]),
///             ..Default::default()
///         },
///         finish_reason: None,
///         logprobs: None,
///     }],
///     system_fingerprint: None,
/// });
///
/// // Chunk 2: continuation of arguments
/// acc.process_chunk(&ChatCompletionChunk {
///     id: "chatcmpl-1".to_string(),
///     object: "chat.completion.chunk".to_string(),
///     created: 0,
///     model: "test".to_string(),
///     choices: vec![ChunkChoice {
///         index: 0,
///         delta: Delta {
///             tool_calls: Some(vec![DeltaToolCall {
///                 index: 0,
///                 id: None,
///                 tool_type: None,
///                 function: Some(DeltaFunction {
///                     name: None,
///                     arguments: Some("\"src/main.rs\"}".to_string()),
///                 }),
///             }]),
///             ..Default::default()
///         },
///         finish_reason: None,
///         logprobs: None,
///     }],
///     system_fingerprint: None,
/// });
///
/// // Finalize and get complete tool calls
/// let tool_calls = acc.finalize();
/// assert_eq!(tool_calls.len(), 1);
/// assert_eq!(tool_calls[0].id, "call_abc");
/// assert_eq!(tool_calls[0].name, "read_file");
/// assert_eq!(tool_calls[0].arguments, r#"{"path":"src/main.rs"}"#);
/// ```
#[derive(Debug, Clone, Default)]
pub struct ToolCallAccumulator {
    /// Map of index → accumulated tool call.
    calls: std::collections::HashMap<u32, AccumulatedToolCall>,
}

/// A complete tool call extracted from streaming deltas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccumulatedToolCallResult {
    /// The tool call ID.
    pub id: String,
    /// The function name.
    pub name: String,
    /// The complete arguments JSON string.
    pub arguments: String,
}

impl ToolCallAccumulator {
    /// Creates a new empty accumulator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes a streaming chunk, accumulating any tool call deltas.
    ///
    /// For each `DeltaToolCall` in the chunk's choices:
    /// - Sets the `id` and `name` if present (first delta for this index)
    /// - Appends the `arguments` string if present (subsequent deltas)
    pub fn process_chunk(&mut self, chunk: &ChatCompletionChunk) {
        for choice in &chunk.choices {
            if let Some(tool_calls) = &choice.delta.tool_calls {
                for delta_tc in tool_calls {
                    let entry = self.calls.entry(delta_tc.index).or_default();

                    if let Some(id) = &delta_tc.id {
                        entry.id = Some(id.clone());
                    }

                    if let Some(func) = &delta_tc.function {
                        if let Some(name) = &func.name {
                            entry.name = Some(name.clone());
                        }
                        if let Some(args) = &func.arguments {
                            entry.arguments.push_str(args);
                        }
                    }
                }
            }
        }
    }

    /// Returns true if any tool calls have been accumulated.
    pub fn has_tool_calls(&self) -> bool {
        !self.calls.is_empty()
    }

    /// Finalizes the accumulator and returns the complete tool calls.
    ///
    /// Tool calls are returned sorted by index. Each result contains
    /// the `id`, `name`, and complete `arguments` string.
    pub fn finalize(self) -> Vec<AccumulatedToolCallResult> {
        let mut entries: Vec<(u32, AccumulatedToolCall)> = self.calls.into_iter().collect();
        entries.sort_by_key(|(index, _)| *index);

        entries
            .into_iter()
            .map(|(_, tc)| AccumulatedToolCallResult {
                id: tc.id.unwrap_or_default(),
                name: tc.name.unwrap_or_default(),
                arguments: tc.arguments,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_chunk(
        tool_calls: Option<Vec<DeltaToolCall>>,
        finish_reason: Option<String>,
    ) -> ChatCompletionChunk {
        ChatCompletionChunk {
            id: "chatcmpl-1".to_string(),
            object: "chat.completion.chunk".to_string(),
            created: 0,
            model: "test".to_string(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: Delta {
                    tool_calls,
                    ..Default::default()
                },
                finish_reason,
                logprobs: None,
            }],
            system_fingerprint: None,
        }
    }

    #[test]
    fn test_accumulator_empty() {
        let acc = ToolCallAccumulator::new();
        assert!(!acc.has_tool_calls());
        assert!(acc.finalize().is_empty());
    }

    #[test]
    fn test_accumulator_single_tool_call() {
        let mut acc = ToolCallAccumulator::new();

        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                id: Some("call_abc".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("read_file".to_string()),
                    arguments: Some("{\"path\":".to_string()),
                }),
            }]),
            None,
        ));

        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                id: None,
                tool_type: None,
                function: Some(DeltaFunction {
                    name: None,
                    arguments: Some("\"src/main.rs\"}".to_string()),
                }),
            }]),
            None,
        ));

        let result = acc.finalize();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "call_abc");
        assert_eq!(result[0].name, "read_file");
        assert_eq!(result[0].arguments, r#"{"path":"src/main.rs"}"#);
    }

    #[test]
    fn test_accumulator_multiple_tool_calls() {
        let mut acc = ToolCallAccumulator::new();

        // First tool call (index 0)
        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                id: Some("call_1".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("read_file".to_string()),
                    arguments: Some("{\"path\":\"a.rs\"}".to_string()),
                }),
            }]),
            None,
        ));

        // Second tool call (index 1)
        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 1,
                id: Some("call_2".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("list_dir".to_string()),
                    arguments: Some("{\"path\":\".\"}".to_string()),
                }),
            }]),
            None,
        ));

        let result = acc.finalize();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].id, "call_1");
        assert_eq!(result[0].name, "read_file");
        assert_eq!(result[1].id, "call_2");
        assert_eq!(result[1].name, "list_dir");
    }

    #[test]
    fn test_accumulator_arguments_concatenated() {
        let mut acc = ToolCallAccumulator::new();

        // Split arguments across 3 chunks
        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                id: Some("call_1".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("test".to_string()),
                    arguments: Some("{\"a\":".to_string()),
                }),
            }]),
            None,
        ));

        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                function: Some(DeltaFunction {
                    arguments: Some("1,".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            None,
        ));

        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                function: Some(DeltaFunction {
                    arguments: Some("\"b\":2}".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            Some("tool_calls".to_string()),
        ));

        let result = acc.finalize();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].arguments, r#"{"a":1,"b":2}"#);
    }

    #[test]
    fn test_accumulator_has_tool_calls() {
        let mut acc = ToolCallAccumulator::new();
        assert!(!acc.has_tool_calls());

        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                id: Some("call_1".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("test".to_string()),
                    arguments: Some("{}".to_string()),
                }),
            }]),
            None,
        ));

        assert!(acc.has_tool_calls());
    }

    #[test]
    fn test_accumulator_no_tool_calls_in_chunk() {
        let mut acc = ToolCallAccumulator::new();

        // Chunk with content only, no tool calls
        acc.process_chunk(&ChatCompletionChunk {
            id: "chatcmpl-1".to_string(),
            object: "chat.completion.chunk".to_string(),
            created: 0,
            model: "test".to_string(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: Delta {
                    content: Some("Hello".to_string()),
                    ..Default::default()
                },
                finish_reason: None,
                logprobs: None,
            }],
            system_fingerprint: None,
        });

        assert!(!acc.has_tool_calls());
        assert!(acc.finalize().is_empty());
    }

    #[test]
    fn test_accumulator_preserves_order_by_index() {
        let mut acc = ToolCallAccumulator::new();

        // Add index 1 first
        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 1,
                id: Some("call_2".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("second".to_string()),
                    arguments: Some("{}".to_string()),
                }),
            }]),
            None,
        ));

        // Then add index 0
        acc.process_chunk(&make_chunk(
            Some(vec![DeltaToolCall {
                index: 0,
                id: Some("call_1".to_string()),
                tool_type: Some("function".to_string()),
                function: Some(DeltaFunction {
                    name: Some("first".to_string()),
                    arguments: Some("{}".to_string()),
                }),
            }]),
            None,
        ));

        let result = acc.finalize();
        assert_eq!(result.len(), 2);
        // Should be sorted by index: 0 first, then 1
        assert_eq!(result[0].id, "call_1");
        assert_eq!(result[0].name, "first");
        assert_eq!(result[1].id, "call_2");
        assert_eq!(result[1].name, "second");
    }
}
