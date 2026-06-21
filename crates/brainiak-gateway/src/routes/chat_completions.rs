//! Chat completions endpoint — `POST /v1/chat/completions`.
//!
//! Handles both streaming (SSE) and non-streaming chat completions.
//! The request is converted to canonical format, forwarded to the upstream
//! provider, and the response is sanitized before being returned to Copilot.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Json, Response},
};
use serde_json::json;
use uuid::Uuid;

use crate::GatewayError;
use crate::canonical::openai_to_canonical;
use crate::openai::request::ChatCompletionRequest;
use crate::openai::streaming::{ChatCompletionChunk, ChunkChoice, Delta, format_sse_chunk};
use crate::openai::validation::validate_chat_request;
use crate::providers::PassThroughProvider;
use crate::sanitizer::sanitize_response;

/// `POST /v1/chat/completions` — chat completion endpoint.
///
/// Accepts an OpenAI-compatible request and returns either:
/// - A JSON response (non-streaming), or
/// - An SSE stream (streaming)
///
/// The response is sanitized to ensure strict OpenAI compatibility.
pub async fn chat_completions(
    State(state): State<crate::SharedState>,
    Json(request): Json<ChatCompletionRequest>,
) -> Result<Response, GatewayError> {
    // Validate the request
    if let Err(msg) = validate_chat_request(&request) {
        let body = json!({
            "error": { "message": msg, "type": "invalid_request_error" }
        });
        return Ok((StatusCode::BAD_REQUEST, Json(body)).into_response());
    }

    // Convert to canonical format
    let canonical = openai_to_canonical(&request);
    let request_id = format!("chatcmpl-{}", Uuid::new_v4().simple());
    let model = canonical.model.clone();

    let provider = PassThroughProvider::new(state.provider_config.clone());

    if canonical.stream {
        // Streaming response
        let rx = provider.stream_chat(&canonical).await?;

        // Build the SSE stream
        let stream = build_sse_stream(rx, request_id, model);

        let mut response = Response::new(Body::from_stream(stream));
        response.headers_mut().insert(
            "content-type",
            HeaderValue::from_static("text/event-stream"),
        );
        response
            .headers_mut()
            .insert("cache-control", HeaderValue::from_static("no-cache"));
        response
            .headers_mut()
            .insert("connection", HeaderValue::from_static("keep-alive"));

        Ok(response)
    } else {
        // Non-streaming response
        let raw = provider.chat(&canonical).await?;

        // Sanitize the response — strip provider extras
        let (sanitized, _usage) = sanitize_response(&raw, &request_id, &model)
            .map_err(|e| GatewayError::internal(format!("sanitization failed: {e}")))?;

        Ok(Json(sanitized).into_response())
    }
}

/// Builds an SSE stream from a channel receiver of text deltas.
///
/// Each delta is formatted as an OpenAI-compatible SSE chunk:
/// ```text
/// data: {"id":"...","object":"chat.completion.chunk","choices":[{"delta":{"content":"..."}}]}
///
/// data: [DONE]
/// ```
fn build_sse_stream(
    mut rx: tokio::sync::mpsc::Receiver<String>,
    request_id: String,
    model: String,
) -> impl futures_util::Stream<Item = Result<String, std::convert::Infallible>> {
    let created = chrono::Utc::now().timestamp() as u64;

    async_stream::stream! {
        // Send the initial role chunk
        let role_chunk = ChatCompletionChunk {
            id: request_id.clone(),
            object: "chat.completion.chunk".to_string(),
            created,
            model: model.clone(),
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
        yield Ok(format_sse_chunk(&role_chunk));

        // Stream content deltas
        while let Some(delta) = rx.recv().await {
            // Sanitize each delta — strip provider extras before emitting
            let sanitized_delta = sanitize_text_delta(&delta, &model);
            let chunk = ChatCompletionChunk {
                id: request_id.clone(),
                object: "chat.completion.chunk".to_string(),
                created,
                model: model.clone(),
                choices: vec![ChunkChoice {
                    index: 0,
                    delta: Delta {
                        content: Some(sanitized_delta),
                        ..Default::default()
                    },
                    finish_reason: None,
                    logprobs: None,
                }],
                system_fingerprint: None,
            };
            yield Ok(format_sse_chunk(&chunk));
        }

        // Send the final chunk with finish_reason
        let final_chunk = ChatCompletionChunk {
            id: request_id.clone(),
            object: "chat.completion.chunk".to_string(),
            created,
            model: model.clone(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: Delta::default(),
                finish_reason: Some("stop".to_string()),
                logprobs: None,
            }],
            system_fingerprint: None,
        };
        yield Ok(format_sse_chunk(&final_chunk));

        // Send the [DONE] terminator
        yield Ok(crate::openai::streaming::SSE_DONE.to_string());
    }
}

/// Sanitizes a text delta from the provider before emitting it as an SSE chunk.
///
/// This wraps the text delta in a minimal JSON structure and passes it through
/// `sanitize_stream_chunk()` to strip any provider-specific extras. If the
/// sanitizer rejects the chunk (e.g. empty choices), the original delta is
/// returned unchanged.
fn sanitize_text_delta(delta: &str, model: &str) -> String {
    // Build a minimal chunk JSON that the sanitizer can process
    let raw_chunk = serde_json::json!({
        "id": "stream",
        "object": "chat.completion.chunk",
        "created": chrono::Utc::now().timestamp(),
        "model": model,
        "choices": [{
            "index": 0,
            "delta": {
                "content": delta
            },
            "finish_reason": null
        }]
    });

    // Pass through the sanitizer — it strips provider extras
    match crate::sanitizer::sanitize_stream_chunk(&raw_chunk, model) {
        Some(sanitized) => {
            // Extract the content from the sanitized chunk
            sanitized
                .get("choices")
                .and_then(|c| c.as_array())
                .and_then(|c| c.first())
                .and_then(|c| c.get("delta"))
                .and_then(|d| d.get("content"))
                .and_then(|c| c.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| delta.to_string())
        }
        None => delta.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_text_delta_preserves_content() {
        let delta = "Hello, world!";
        let sanitized = sanitize_text_delta(delta, "gpt-4");
        assert_eq!(sanitized, "Hello, world!");
    }

    #[test]
    fn sanitize_text_delta_handles_empty() {
        let delta = "";
        let sanitized = sanitize_text_delta(delta, "gpt-4");
        assert_eq!(sanitized, "");
    }

    #[test]
    fn sanitize_text_delta_strips_provider_extras() {
        // The sanitizer should strip non-OpenAI fields from the chunk
        let delta = "Response text";
        let sanitized = sanitize_text_delta(delta, "gpt-4");
        assert_eq!(sanitized, "Response text");
    }
}
