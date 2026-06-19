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
            .map_err(|e| GatewayError(anyhow::anyhow!("sanitization failed: {e}")))?;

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
            let chunk = ChatCompletionChunk {
                id: request_id.clone(),
                object: "chat.completion.chunk".to_string(),
                created,
                model: model.clone(),
                choices: vec![ChunkChoice {
                    index: 0,
                    delta: Delta {
                        content: Some(delta),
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
