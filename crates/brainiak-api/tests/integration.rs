use anyhow::Result;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use brainiak_api::{AppState, SharedState};
use brainiak_core::{RuntimeMode, StorageMode, Workspace};
use brainiak_models::{
    BrainiakRole, ExecutionPolicy, LoadPolicy, ModelCapability, ResourceBudget, RoleBinding,
    default_model_catalog,
};
use chrono::Utc;
use std::sync::Arc;
use tower::ServiceExt;

/// Create a fresh test AppState backed by a temporary directory.
fn test_state() -> Result<SharedState> {
    let dir = tempfile::tempdir()?;
    let state = AppState::new(dir.path().to_path_buf())?;
    Ok(Arc::new(state))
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
async fn test_model_catalog_and_recommendations_require_auth_and_return_explanations() {
    let state = test_state().unwrap();
    let api_key = state.api_key.clone();
    let router = brainiak_api::build_router(state);

    let response = router
        .clone()
        .oneshot(get("/api/v1/models/catalog", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = router
        .clone()
        .oneshot(get("/api/v1/models/catalog", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let catalog: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(catalog["entries"].as_array().unwrap().len() >= 4);
    assert!(catalog["entries"][0]["descriptor"]["capabilities"].is_array());
    assert!(catalog["entries"][0]["recipes"][0]["peak_ram"]["bytes"].is_number());

    let response = router
        .clone()
        .oneshot(get(
            "/api/v1/models/recommendations?role=embedding&preset=remote_only",
            Some(&api_key),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let recommendations: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(recommendations["hardware"].is_object());
    assert!(recommendations["recommendation"]["excluded"].is_array());

    let response = router
        .clone()
        .oneshot(get("/api/v1/models/installed", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let installed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(installed["count"], 0);

    let response = router
        .clone()
        .oneshot(get("/api/v1/models/benchmarks", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let benchmarks: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(benchmarks["count"], 0);
}

#[tokio::test]
async fn test_model_stack_preview_requires_consent_for_activation() {
    let state = test_state().unwrap();
    let api_key = state.api_key.clone();
    let router = brainiak_api::build_router(state);

    let response = router
        .clone()
        .oneshot(get("/api/v1/model-stacks", Some(&api_key)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let stacks: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stacks["count"], 0);

    let preview = post_json(
        "/api/v1/model-stacks/preview",
        serde_json::json!({
            "workspace_id": "workspace",
            "request_id": "preview-1",
            "max_ram_bytes": 1024,
            "max_disk_bytes": 1024
        }),
        Some(&api_key),
    );
    let response = router.clone().oneshot(preview).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let preview: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(preview["workspace_id"], "workspace");
    assert!(preview["admission"]["reasons"].is_array());
    assert_eq!(preview["consent"]["load_consent"], false);

    let activation = post_json(
        "/api/v1/model-stacks/activate",
        serde_json::json!({
            "workspace_id": "workspace",
            "request_id": "activate-1"
        }),
        Some(&api_key),
    );
    let response = router.oneshot(activation).await.unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn test_model_stack_admission_uses_role_budget_and_persists_failed_activation() {
    let state = test_state().unwrap();
    let api_key = state.api_key.clone();
    let storage = state.get_storage().unwrap();
    storage
        .create_workspace(&Workspace {
            id: "workspace".to_string(),
            name: "Workspace".to_string(),
            roots: vec![".".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: RuntimeMode::DeterministicOnly,
            created_at: Utc::now(),
        })
        .unwrap();
    let entry = default_model_catalog()
        .entries
        .into_iter()
        .find(|entry| {
            entry
                .descriptor
                .capabilities
                .contains(&ModelCapability::Embedding)
        })
        .unwrap();
    storage.save_model_descriptor(&entry.descriptor).unwrap();
    let recipe = entry.recipes.into_iter().next().unwrap();
    storage.save_model_recipe(&recipe).unwrap();
    storage
        .save_role_binding(
            "workspace",
            &RoleBinding {
                role: BrainiakRole::Embedding,
                model_id: entry.descriptor.id.clone(),
                enabled: true,
                required: true,
                load_policy: LoadPolicy::AlwaysLoaded,
                execution_policy: ExecutionPolicy {
                    preferred_provider: Some("cpu".to_string()),
                    fallback_providers: vec![],
                    allow_fallback: false,
                },
                resource_budget: ResourceBudget {
                    max_loaded_models: 1,
                    max_ram_bytes: 2 * 1024 * 1024 * 1024,
                    max_disk_bytes: 2 * 1024 * 1024 * 1024,
                    max_batch_size: 1,
                },
                data_flow: brainiak_models::DataFlowPolicy::LocalOnly,
            },
        )
        .unwrap();
    drop(storage);

    let router = brainiak_api::build_router(state.clone());
    let response = router
        .clone()
        .oneshot(post_json(
            "/api/v1/model-stacks/preview",
            serde_json::json!({
                "workspace_id": "workspace",
                "request_id": "preview-bound",
                "max_ram_bytes": 1
            }),
            Some(&api_key),
        ))
        .await
        .unwrap();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let preview: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(preview["admission"]["admitted"], false);
    assert_eq!(preview["roles"].as_array().unwrap().len(), 1);
    assert_eq!(preview["roles"][0]["role"], "embedding");

    let response = router
        .oneshot(post_json(
            "/api/v1/model-stacks/activate",
            serde_json::json!({
                "workspace_id": "workspace",
                "request_id": "activate-bound",
                "load_consent": true
            }),
            Some(&api_key),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let activation: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(activation["ok"], false);
    assert_eq!(activation["active"], false);
    assert_eq!(activation["report"]["activated"], false);
    let persisted = state
        .get_storage()
        .unwrap()
        .get_stack_state("workspace", "default")
        .unwrap()
        .unwrap();
    assert!(!persisted.active);
}

#[tokio::test]
async fn test_model_lifecycle_mutations_are_audited_without_secret_or_repo_content() {
    let state = test_state().unwrap();
    let _api_key = state.api_key.clone();
    let storage = state.get_storage().unwrap();
    storage
        .create_workspace(&Workspace {
            id: "workspace".to_string(),
            name: "Workspace".to_string(),
            roots: vec![".".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: RuntimeMode::DeterministicOnly,
            created_at: Utc::now(),
        })
        .unwrap();
    drop(storage);

    let router = brainiak_api::build_router(state.clone());
    let activation = post_json(
        "/api/v1/model-stacks/activate",
        serde_json::json!({
            "workspace_id": "workspace",
            "request_id": "audit-activate",
            "load_consent": true
        }),
        Some(&state.api_key),
    );
    let response = router.oneshot(activation).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let _ = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();

    let events = state
        .get_storage()
        .unwrap()
        .search_audit_events(
            Some("workspace"),
            Some("model.stack.activate"),
            None,
            None,
            10,
        )
        .unwrap();
    assert_eq!(events.len(), 1);
    assert!(!events[0].detail.contains("Bearer "));
    assert!(!events[0].detail.contains("api_key"));
    assert!(!events[0].detail.contains("fn "));
}

#[tokio::test]
async fn test_version_returns_semver() {
    let state = test_state().unwrap();
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
    let api_key = state.api_key.clone();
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
