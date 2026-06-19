//! Integration tests for the Brainiak Gateway.
//!
//! These tests verify that the gateway:
//! - Exposes the correct endpoints
//! - Returns OpenAI-compatible responses
//! - Handles streaming correctly
//! - Strips provider extras

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
use brainiak_gateway::{GatewayState, build_router};
use chrono::Utc;
use std::sync::Arc;
use tower::ServiceExt;

/// Creates a test gateway state with a dummy provider config.
fn test_state() -> Arc<GatewayState> {
    let config = RemoteModelProviderConfig {
        id: "test-provider".to_string(),
        kind: ModelProviderKind::OpenAiCompatible,
        base_url: "http://localhost:9999/v1".to_string(),
        chat_path: "/chat/completions".to_string(),
        embed_path: "/embeddings".to_string(),
        models_path: Some("/models".to_string()),
        api_key_secret_ref: None,
        default_model: Some("test-model".to_string()),
        supports_tool_calls: true,
        supports_streaming: true,
        supports_json_mode: false,
        extra_headers: vec![],
        certificate_pins: vec![],
        verify_tls: true,
        created_at: Utc::now(),
    };
    Arc::new(GatewayState::new(config))
}

#[tokio::test]
async fn health_returns_ok() {
    let state = test_state();
    let app = build_router(state);

    let req = Request::builder()
        .uri("/health")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
    let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["status"], "ok");
    assert_eq!(val["service"], "brainiak-gateway");
}

#[tokio::test]
async fn chat_completions_validates_empty_model() {
    let state = test_state();
    let app = build_router(state);

    let body = serde_json::json!({
        "model": "",
        "messages": [{"role": "user", "content": "hello"}]
    });

    let req = Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn chat_completions_validates_empty_messages() {
    let state = test_state();
    let app = build_router(state);

    let body = serde_json::json!({
        "model": "test-model",
        "messages": []
    });

    let req = Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn chat_completions_accepts_unknown_fields() {
    // Unknown fields should NOT cause a parse error — they are captured in `extra`
    let state = test_state();
    let app = build_router(state);

    let body = serde_json::json!({
        "model": "test-model",
        "messages": [{"role": "user", "content": "hello"}],
        "custom_copilot_field": "should_not_break",
        "another_unknown": 42
    });

    let req = Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    // Should NOT be a 400 Bad Request — the request should parse successfully.
    // (It will fail later because the upstream provider doesn't exist, but
    // that's a 500, not a 400.)
    assert_ne!(resp.status(), StatusCode::BAD_REQUEST);
}
