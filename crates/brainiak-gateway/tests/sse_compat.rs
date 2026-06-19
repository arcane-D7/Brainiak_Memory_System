//! SSE format compatibility tests.
//!
//! These tests validate that the Copilot-facing SSE stream stays strictly
//! OpenAI-compatible (`data:` lines only, `data: [DONE]` terminator) while
//! a separate dashboard/event channel could still carry custom SSE events
//! such as `event:` lines.

use brainiak_gateway::openai::streaming::{
    ChatCompletionChunk, ChunkChoice, Delta, SSE_DONE, format_sse_chunk,
};

#[test]
fn sse_format_is_data_prefix() {
    let chunk = ChatCompletionChunk {
        id: "chatcmpl-test".to_string(),
        object: "chat.completion.chunk".to_string(),
        created: 1_700_000_000,
        model: "test-model".to_string(),
        choices: vec![ChunkChoice {
            index: 0,
            delta: Delta {
                content: Some("hello".to_string()),
                ..Default::default()
            },
            finish_reason: None,
            logprobs: None,
        }],
        system_fingerprint: None,
    };

    let line = format_sse_chunk(&chunk);
    assert!(
        line.starts_with("data: "),
        "SSE chunk must start with 'data: ': {line}"
    );
    assert!(
        line.ends_with("\n\n"),
        "SSE chunk must end with double newline: {line}"
    );
}

#[test]
fn sse_terminates_with_done() {
    assert_eq!(SSE_DONE, "data: [DONE]\n\n");
    assert!(SSE_DONE.starts_with("data: "));
    assert!(SSE_DONE.contains("[DONE]"));
    assert!(SSE_DONE.ends_with("\n\n"));
}

#[test]
fn no_custom_events_in_copilot_stream() {
    let chunk = ChatCompletionChunk {
        id: "chatcmpl-test".to_string(),
        object: "chat.completion.chunk".to_string(),
        created: 1_700_000_000,
        model: "test-model".to_string(),
        choices: vec![ChunkChoice {
            index: 0,
            delta: Delta {
                role: Some("assistant".to_string()),
                ..Default::default()
            },
            finish_reason: None,
            logprobs: None,
        }],
        system_fingerprint: None,
    };

    let line = format_sse_chunk(&chunk);
    assert!(
        !line.starts_with("event:"),
        "Copilot stream must not use event: lines"
    );
    assert!(
        !line.contains("\nevent:"),
        "Copilot stream must not contain custom events"
    );
    assert!(line.starts_with("data: "));
}

#[test]
fn custom_events_available_on_dashboard_channel() {
    // The dashboard/event channel is allowed to emit custom SSE `event:` lines.
    // This helper demonstrates the expected shape; it is distinct from the
    // OpenAI-compatible Copilot stream which only uses `data:` lines.
    fn format_dashboard_event(event: &str, data: &str) -> String {
        format!("event: {event}\ndata: {data}\n\n")
    }

    let line = format_dashboard_event("metric", "{\"requests\":1}");
    assert!(line.starts_with("event: "));
    assert!(line.contains("\ndata: "));
    assert!(line.ends_with("\n\n"));
}
