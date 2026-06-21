//! OpenAI-compatible integration tests for the Brainiak Gateway.
//!
//! These tests exercise `/v1/chat/completions` end-to-end using a mock
//! upstream provider served by a local Axum application. The gateway app
//! itself is driven with `tower::ServiceExt::oneshot`.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::{
    Json, Router,
    routing::{get, post},
};
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
use brainiak_gateway::{GatewayState, build_router};
use chrono::Utc;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tower::ServiceExt;

const FIXTURES_DIR: &str = "tests/fixtures";

const SSE_BODY: &str = r#"data: {"id":"chatcmpl-mock","object":"chat.completion.chunk","created":1700000000,"model":"test-streaming","choices":[{"index":0,"delta":{"content":"Hello"}}]}

data: {"id":"chatcmpl-mock","object":"chat.completion.chunk","created":1700000000,"model":"test-streaming","choices":[{"index":0,"delta":{"content":" world"}}]}

data: [DONE]

"#;

fn provider_config(addr: SocketAddr) -> RemoteModelProviderConfig {
    RemoteModelProviderConfig {
        id: "mock-provider".to_string(),
        kind: ModelProviderKind::OpenAiCompatible,
        base_url: format!("http://{addr}/v1"),
        chat_path: "/chat/completions".to_string(),
        embed_path: "/embeddings".to_string(),
        models_path: Some("/models".to_string()),
        api_key_secret_ref: None,
        default_model: Some("test-model".to_string()),
        supports_tool_calls: true,
        supports_streaming: true,
        supports_json_mode: true,
        extra_headers: vec![],
        certificate_pins: vec![],
        verify_tls: true,
        created_at: Utc::now(),
    }
}

fn gateway_state(addr: SocketAddr) -> Arc<GatewayState> {
    Arc::new(GatewayState::new(provider_config(addr)))
}

async fn start_mock_provider() -> SocketAddr {
    let app = Router::new()
        .route("/v1/chat/completions", post(mock_chat_handler))
        .route("/v1/models", get(mock_models_handler));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    addr
}

fn json_response(status: StatusCode, body: Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn sse_response(body: &'static str) -> Response<Body> {
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .body(Body::from(body))
        .unwrap()
}

async fn mock_chat_handler(Json(payload): Json<Value>) -> Response<Body> {
    let model = payload
        .get("model")
        .and_then(|m| m.as_str())
        .unwrap_or("test-model");
    let stream_requested = payload
        .get("stream")
        .and_then(|s| s.as_bool())
        .unwrap_or(false);

    if stream_requested && model == "test-model" {
        // Default model streaming: behave like the dedicated streaming case.
        return sse_response(SSE_BODY);
    }

    match model {
        "test-streaming" => sse_response(SSE_BODY),

        "test-tool-calls" => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-tool",
                "object": "chat.completion",
                "created": 1700000000,
                "model": "test-tool-calls",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [{
                            "id": "call_1",
                            "type": "function",
                            "function": { "name": "read_file", "arguments": "{\"path\":\"src/lib.rs\"}" }
                        }]
                    },
                    "finish_reason": "tool_calls"
                }],
                "usage": { "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15 }
            }),
        ),

        "test-parallel-tool-calls" => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-tools",
                "object": "chat.completion",
                "created": 1700000000,
                "model": "test-parallel-tool-calls",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [
                            {
                                "id": "call_a",
                                "type": "function",
                                "function": { "name": "list_files", "arguments": "{\"directory\":\".\"}" }
                            },
                            {
                                "id": "call_b",
                                "type": "function",
                                "function": { "name": "read_file", "arguments": "{\"path\":\"Cargo.toml\"}" }
                            }
                        ]
                    },
                    "finish_reason": "tool_calls"
                }],
                "usage": { "prompt_tokens": 20, "completion_tokens": 10, "total_tokens": 30 }
            }),
        ),

        "test-tool-result" => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-result",
                "object": "chat.completion",
                "created": 1700000000,
                "model": "test-tool-result",
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": "The file path is `src/lib.rs`." },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 8, "completion_tokens": 8, "total_tokens": 16 }
            }),
        ),

        "test-json-schema" => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-json",
                "object": "chat.completion",
                "created": 1700000000,
                "model": "test-json-schema",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": "{\"refactored\":true,\"uses_result\":true}"
                    },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 12, "completion_tokens": 12, "total_tokens": 24 }
            }),
        ),

        "test-empty-content" => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-empty",
                "object": "chat.completion",
                "created": 1700000000,
                "model": "test-empty-content",
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": null },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 5, "completion_tokens": 0, "total_tokens": 5 }
            }),
        ),

        "test-long-messages" => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-long",
                "object": "chat.completion",
                "created": 1700000000,
                "model": "test-long-messages",
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": "Acknowledged." },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 25000, "completion_tokens": 2, "total_tokens": 25002 }
            }),
        ),

        "test-provider-error" => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "error": { "message": "provider down", "type": "provider_error" } }),
        ),

        "test-invalid-provider" => json_response(
            StatusCode::OK,
            json!({ "id": "bad", "model": "test-invalid-provider" }),
        ),

        "test-rate-limit" => json_response(
            StatusCode::TOO_MANY_REQUESTS,
            json!({ "error": { "message": "rate limit exceeded", "type": "rate_limit_error" } }),
        ),

        "test-timeout" => json_response(
            StatusCode::REQUEST_TIMEOUT,
            json!({ "error": { "message": "upstream timeout", "type": "timeout_error" } }),
        ),

        _ => json_response(
            StatusCode::OK,
            json!({
                "id": "chatcmpl-default",
                "object": "chat.completion",
                "created": 1700000000,
                "model": model,
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": "Hello, world!" },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 5, "completion_tokens": 5, "total_tokens": 10 }
            }),
        ),
    }
}

async fn mock_models_handler() -> Response<Body> {
    let fixture_path = format!("{FIXTURES_DIR}/copilot/model-list.json");
    let content = tokio::fs::read_to_string(&fixture_path)
        .await
        .expect("failed to read model-list.json fixture");
    json_response(StatusCode::OK, serde_json::from_str(&content).unwrap())
}

async fn chat_request(state: Arc<GatewayState>, body: Value) -> Response<Body> {
    let app = build_router(state);
    let req = Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    app.oneshot(req).await.unwrap()
}

async fn body_json(resp: Response<Body>) -> Value {
    let bytes = axum::body::to_bytes(resp.into_body(), 10_000_000)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn body_text(resp: Response<Body>) -> String {
    let bytes = axum::body::to_bytes(resp.into_body(), 10_000_000)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn streaming_request(model: &str) -> Value {
    json!({
        "model": model,
        "messages": [{"role": "user", "content": "Say hello."}],
        "stream": true
    })
}

fn non_streaming_request(model: &str) -> Value {
    json!({
        "model": model,
        "messages": [{"role": "user", "content": "Say hello."}],
        "stream": false
    })
}

/// Loads a JSON fixture from the tests/fixtures/copilot/ directory.
fn load_fixture(name: &str) -> Value {
    let path = format!("tests/fixtures/copilot/{name}");
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read fixture {path}: {e}"));
    serde_json::from_str(&content)
        .unwrap_or_else(|e| panic!("failed to parse fixture {path} as JSON: {e}"))
}

#[tokio::test]
async fn non_streaming_chat_returns_valid_response() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, non_streaming_request("test-model")).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["object"], "chat.completion");
    assert!(body["id"].as_str().is_some());
    assert!(!body["choices"].as_array().unwrap().is_empty());
    assert_eq!(body["choices"][0]["message"]["role"], "assistant");
}

#[tokio::test]
async fn streaming_chat_returns_sse_format() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, streaming_request("test-streaming")).await;

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok()),
        Some("text/event-stream")
    );

    let text = body_text(resp).await;
    assert!(text.starts_with("data: "));
    assert!(text.contains("data: [DONE]"));
    assert!(text.ends_with("\n\n"));
    assert!(!text.contains("event:"));
}

#[tokio::test]
async fn tool_calls_in_response() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let body = json!({
        "model": "test-tool-calls",
        "messages": [{"role": "user", "content": "Read src/lib.rs"}],
        "tools": [{
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read a file.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }
        }],
        "tool_choice": "auto",
        "stream": false
    });
    let resp = chat_request(state, body).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    let tool_calls = json["choices"][0]["message"]["tool_calls"].as_array();
    assert!(tool_calls.is_some());
    assert_eq!(tool_calls.unwrap().len(), 1);
    assert_eq!(json["choices"][0]["finish_reason"], "tool_calls");
}

#[tokio::test]
async fn parallel_tool_calls() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let body = json!({
        "model": "test-parallel-tool-calls",
        "messages": [{"role": "user", "content": "List files and read Cargo.toml"}],
        "tools": [
            {
                "type": "function",
                "function": {
                    "name": "list_files",
                    "description": "List files.",
                    "parameters": {
                        "type": "object",
                        "properties": { "directory": { "type": "string" } },
                        "required": ["directory"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "read_file",
                    "description": "Read a file.",
                    "parameters": {
                        "type": "object",
                        "properties": { "path": { "type": "string" } },
                        "required": ["path"]
                    }
                }
            }
        ],
        "stream": false
    });
    let resp = chat_request(state, body).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    let tool_calls = json["choices"][0]["message"]["tool_calls"]
        .as_array()
        .unwrap();
    assert!(tool_calls.len() >= 2);
    assert_eq!(json["choices"][0]["finish_reason"], "tool_calls");
}

#[tokio::test]
async fn tool_result_messages() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let body = json!({
        "model": "test-tool-result",
        "messages": [
            {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": { "name": "read_file", "arguments": "{\"path\":\"src/lib.rs\"}" }
                }]
            },
            {
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "pub mod config;"
            }
        ],
        "stream": false
    });
    let resp = chat_request(state, body).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert!(json["choices"][0]["message"]["content"].as_str().is_some());
}

#[tokio::test]
async fn json_schema_response_format() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let body = json!({
        "model": "test-json-schema",
        "messages": [{"role": "user", "content": "Return JSON."}],
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "refactor",
                "schema": {
                    "type": "object",
                    "properties": {
                        "refactored": { "type": "boolean" },
                        "uses_result": { "type": "boolean" }
                    }
                }
            }
        },
        "stream": false
    });
    let resp = chat_request(state, body).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    let content = json["choices"][0]["message"]["content"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(content).unwrap();
    assert!(parsed.get("refactored").is_some());
}

#[tokio::test]
async fn empty_content_handled() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, non_streaming_request("test-empty-content")).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert!(json["choices"][0]["message"].get("content").is_none());
    assert_eq!(json["choices"][0]["message"]["role"], "assistant");
}

#[tokio::test]
async fn long_messages_handled() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let long_text = "word ".repeat(20_000);
    let body = json!({
        "model": "test-long-messages",
        "messages": [{"role": "user", "content": long_text}],
        "stream": false
    });
    let resp = chat_request(state, body).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert!(json["choices"][0]["message"]["content"].as_str().is_some());
}

#[tokio::test]
async fn provider_error_normalized() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, non_streaming_request("test-provider-error")).await;

    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    let json = body_json(resp).await;
    assert_eq!(json["error"]["type"], "provider_error");
}

#[tokio::test]
async fn invalid_provider_response_handled() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, non_streaming_request("test-invalid-provider")).await;

    assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let json = body_json(resp).await;
    assert_eq!(json["error"]["type"], "gateway_error");
}

#[tokio::test]
async fn rate_limit_response() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, non_streaming_request("test-rate-limit")).await;

    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    let json = body_json(resp).await;
    assert_eq!(json["error"]["type"], "rate_limit_error");
    let message = json["error"]["message"].as_str().unwrap().to_lowercase();
    assert!(message.contains("429"));
}

#[tokio::test]
async fn timeout_handling() {
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let resp = chat_request(state, non_streaming_request("test-timeout")).await;

    assert_eq!(resp.status(), StatusCode::REQUEST_TIMEOUT);
    let json = body_json(resp).await;
    assert_eq!(json["error"]["type"], "timeout_error");
    let message = json["error"]["message"].as_str().unwrap().to_lowercase();
    assert!(message.contains("408") || message.contains("timeout"));
}

#[tokio::test]
async fn models_endpoint_returns_valid_list() {
    // UX-4302: GET /v1/models returns a valid OpenAI-compatible model list
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let app = build_router(state);
    let req = Request::builder()
        .method("GET")
        .uri("/v1/models")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    assert_eq!(body["object"], "list");
    assert!(body["data"].is_array());
    assert!(!body["data"].as_array().unwrap().is_empty());

    // Verify each model has required OpenAI fields
    for model in body["data"].as_array().unwrap() {
        assert!(model["id"].is_string(), "model id must be a string");
        assert_eq!(model["object"], "model", "object must be 'model'");
        assert!(model["created"].is_number(), "created must be a number");
        assert!(model["owned_by"].is_string(), "owned_by must be a string");
    }
}

// ---------------------------------------------------------------------------
// Fixture-based tests (UX-4307)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn fixture_simple_chat_passes() {
    // UX-4307: simple-chat.json fixture is accepted and returns valid response
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let fixture = load_fixture("simple-chat.json");
    let resp = chat_request(state, fixture).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["object"], "chat.completion");
    assert!(!json["choices"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn fixture_streaming_passes() {
    // UX-4307: streaming.json fixture is accepted and returns SSE format
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let fixture = load_fixture("streaming.json");
    let resp = chat_request(state, fixture).await;

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok()),
        Some("text/event-stream")
    );
    let text = body_text(resp).await;
    assert!(text.starts_with("data: "));
    assert!(text.contains("data: [DONE]"));
}

#[tokio::test]
async fn fixture_tool_call_passes() {
    // UX-4307: tool-call.json fixture is accepted with tools array
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let fixture = load_fixture("tool-call.json");
    let resp = chat_request(state, fixture).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["object"], "chat.completion");
}

#[tokio::test]
async fn fixture_code_edit_passes() {
    // UX-4307: code-edit.json fixture with file_context is accepted
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let fixture = load_fixture("code-edit.json");
    let resp = chat_request(state, fixture).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["object"], "chat.completion");
}

#[tokio::test]
async fn fixture_large_context_passes() {
    // UX-4307: large-context.json fixture with files/symbols arrays is accepted
    let addr = start_mock_provider().await;
    let state = gateway_state(addr);
    let fixture = load_fixture("large-context.json");
    let resp = chat_request(state, fixture).await;

    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["object"], "chat.completion");
}
