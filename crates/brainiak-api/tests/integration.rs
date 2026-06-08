use anyhow::Result;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use brainiak_api::{AppState, SharedState};
use std::sync::Arc;
use tokio::sync::Mutex;
use tower::ServiceExt;

/// Create a fresh test AppState backed by a temporary directory.
fn test_state() -> Result<SharedState> {
    let dir = tempfile::tempdir()?;
    let state = AppState::new(dir.path().to_path_buf())?;
    Ok(Arc::new(Mutex::new(state)))
}

/// Helper to build a request with optional Bearer auth.
fn get(path: &str, token: Option<&str>) -> Request<Body> {
    let mut req = Request::builder().uri(path).method("GET");
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    req.body(Body::empty()).unwrap()
}

fn post_json(path: &str, body: serde_json::Value, token: Option<&str>) -> Request<Body> {
    let mut req = Request::builder()
        .uri(path)
        .method("POST")
        .header("Content-Type", "application/json");
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    req.body(Body::from(body.to_string())).unwrap()
}

fn delete(path: &str, token: Option<&str>) -> Request<Body> {
    let mut req = Request::builder().uri(path).method("DELETE");
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    req.body(Body::empty()).unwrap()
}

// ---------------------------------------------------------------------------
// Health & public endpoints
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_health_returns_ok() {
    let state = test_state().unwrap();
    let router = brainiak_api::build_router(state);
    let response = router.oneshot(get("/api/v1/health", None)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.get("status").and_then(|v| v.as_str()).unwrap(), "ok");
}

#[tokio::test]
async fn test_version_returns_semver() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/version", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let version = json.get("build_string").and_then(|v| v.as_str()).unwrap();
    assert!(!version.is_empty());
}

#[tokio::test]
async fn test_local_key_returns_api_key() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/local-key", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let key = json.get("key").and_then(|v| v.as_str()).unwrap();
    assert!(!key.is_empty());
    assert_eq!(key, api_key);
}

// ---------------------------------------------------------------------------
// Auth-protected endpoints
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_workspaces_crud() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);

    // 1. List should be empty initially.
    let response = router
        .clone()
        .oneshot(get("/api/v1/workspaces", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let list = json.as_array().unwrap();
    assert!(list.is_empty());

    // 2. Create a workspace with all required fields.
    let create_body = serde_json::json!({
        "id": "ws-test",
        "name": "Test Workspace",
        "roots": ["/tmp/test"],
        "storage_mode": "local_only",
        "runtime_mode": "external_ide_subagent",
        "created_at": "2026-06-02T00:00:00Z"
    });
    let response = router
        .clone()
        .oneshot(post_json("/api/v1/workspaces", create_body, Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // 3. List again — should have one workspace.
    let response = router
        .clone()
        .oneshot(get("/api/v1/workspaces", Some(&api_key)))
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].get("id").and_then(|v| v.as_str()).unwrap(),
        "ws-test"
    );

    // 4. Get by id.
    let response = router
        .clone()
        .oneshot(get("/api/v1/workspaces/ws-test", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let ws: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(ws.get("id").and_then(|v| v.as_str()).unwrap(), "ws-test");

    // 5. Delete workspace.
    let response = router
        .clone()
        .oneshot(delete("/api/v1/workspaces/ws-test", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // 6. List should be empty again.
    let response = router
        .oneshot(get("/api/v1/workspaces", Some(&api_key)))
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert!(list.is_empty());
}

#[tokio::test]
async fn test_unauthenticated_request_fails() {
    let state = test_state().unwrap();
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/workspaces", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_invalid_token_fails() {
    let state = test_state().unwrap();
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/workspaces", Some("invalid-token")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------------
// Model providers
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_providers_crud() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);

    // 1. List should be empty.
    let response = router
        .clone()
        .oneshot(get("/api/v1/providers", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert!(list.is_empty());

    // 2. Add a provider.
    let provider = serde_json::json!({
        "id": "test-ollama",
        "kind": "ollama_http",
        "base_url": "http://localhost:11434",
        "chat_path": "/api/chat",
        "embed_path": "/api/embed",
        "models_path": null,
        "api_key_secret_ref": null,
        "default_model": "llama3",
        "supports_tool_calls": false,
        "supports_streaming": true,
        "supports_json_mode": false,
        "extra_headers": [],
        "created_at": "2026-06-02T00:00:00Z"
    });
    let response = router
        .clone()
        .oneshot(post_json("/api/v1/providers", provider, Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // 3. List again — should have one provider.
    let response = router
        .clone()
        .oneshot(get("/api/v1/providers", Some(&api_key)))
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(list.len(), 1);

    // 4. Get by id.
    let response = router
        .clone()
        .oneshot(get("/api/v1/providers/test-ollama", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // 5. Delete provider.
    let response = router
        .clone()
        .oneshot(delete("/api/v1/providers/test-ollama", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // 6. List should be empty again.
    let response = router
        .oneshot(get("/api/v1/providers", Some(&api_key)))
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert!(list.is_empty());
}

// ---------------------------------------------------------------------------
// Subagents
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_subagents_empty_list() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/subagents", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert!(list.is_empty());
}

// ---------------------------------------------------------------------------
// Backup
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_backup_list_empty() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/backup/ws-test/list", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        json.get("backups")
            .and_then(|v| v.as_array())
            .unwrap()
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_settings_empty() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/settings", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json.is_object());
    assert!(!json.get("password_set").and_then(|v| v.as_bool()).unwrap());
}

#[tokio::test]
async fn test_settings_save_and_get() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);

    // Save a setting (PUT).
    let save = serde_json::json!({
        "startup_mode": "dark",
        "terminal_app": "wt.exe"
    });
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/settings")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {}", api_key))
                .body(Body::from(save.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Read it back.
    let response = router
        .oneshot(get("/api/v1/settings", Some(&api_key)))
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        json.get("startup_mode").and_then(|v| v.as_str()).unwrap(),
        "dark"
    );
    assert_eq!(
        json.get("terminal_app").and_then(|v| v.as_str()).unwrap(),
        "wt.exe"
    );
}

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_audit_empty() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/audit", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json.is_object());
    assert!(json.get("events").and_then(|v| v.as_array()).is_some());
    assert_eq!(
        json.get("count")
            .and_then(|v| v.as_number())
            .unwrap()
            .as_i64()
            .unwrap(),
        0
    );
}

// ---------------------------------------------------------------------------
// Knowledge
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_knowledge_empty() {
    let state = test_state().unwrap();
    let api_key = {
        let s = state.lock().await;
        s.api_key.clone()
    };
    let router = brainiak_api::build_router(state);
    let response = router
        .oneshot(get("/api/v1/knowledge", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json.is_object());
    assert!(json.get("facts").and_then(|v| v.as_array()).is_some());
    assert_eq!(
        json.get("total")
            .and_then(|v| v.as_number())
            .unwrap()
            .as_i64()
            .unwrap(),
        0
    );
}
