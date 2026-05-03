use anyhow::Result;
use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderValue, Method, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response, Json},
    routing::{delete, get, post},
};
use base64::Engine as _;
use brainiak_core::{Workspace, RemoteModelProviderConfig};
use brainiak_models::{validate_provider_config, create_client};
use brainiak_storage::Storage;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Shared application state
// ---------------------------------------------------------------------------

pub struct AppState {
    pub storage: Storage,
    pub base_dir: PathBuf,
    pub providers_path: PathBuf,
    /// Auto-generated API key stored in SQLite config.
    /// Required in `Authorization: Bearer <key>` for all routes except /health.
    pub api_key: String,
}

pub type SharedState = Arc<Mutex<AppState>>;

impl AppState {
    pub fn new(base_dir: PathBuf) -> Result<Self> {
        let db_path = base_dir.join("auth.db");
        let storage = Storage::open(db_path.to_str().ok_or_else(|| anyhow::anyhow!("invalid db path"))?)?;
        let providers_path = base_dir.join("providers.json");
        let api_key = Self::load_or_create_api_key(&storage)?;
        Ok(Self { storage, base_dir, providers_path, api_key })
    }

    /// Returns the API key. On first call, generates and persists a new key.
    pub fn load_or_create_api_key(storage: &Storage) -> Result<String> {
        if let Some(key) = storage.get_config("api_key")? {
            return Ok(key);
        }
        let key = generate_api_key();
        storage.put_config("api_key", &key)?;
        Ok(key)
    }

    fn load_providers(&self) -> Vec<RemoteModelProviderConfig> {
        std::fs::read_to_string(&self.providers_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_providers(&self, providers: &[RemoteModelProviderConfig]) -> Result<()> {
        std::fs::write(&self.providers_path, serde_json::to_vec_pretty(providers)?)?;
        Ok(())
    }
}

/// Generates a cryptographically random URL-safe base64 API key (256 bits).
fn generate_api_key() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Constant-time string comparison to prevent timing attacks.
/// Does NOT short-circuit on length mismatch to avoid leaking the expected key length.
fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let len = a.len().max(b.len());
    // Accumulate XOR differences across all positions (padding shorter side with 0).
    let diff = (0..len).fold(0u8, |acc, i| {
        acc | (a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0))
    });
    // Both conditions must hold: no byte differed AND lengths are equal.
    diff == 0 && a.len() == b.len()
}

// ---------------------------------------------------------------------------
// Auth middleware
// ---------------------------------------------------------------------------

async fn auth_middleware(
    State(state): State<SharedState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    // Health check is always public.
    if req.uri().path() == "/api/v1/health" {
        return next.run(req).await;
    }

    let expected = state.lock().await.api_key.clone();

    let provided = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();

    if !constant_time_eq(provided, &expected) {
        let body = json!({ "error": "unauthorized" });
        return (StatusCode::UNAUTHORIZED, Json(body)).into_response();
    }

    next.run(req).await
}


// ---------------------------------------------------------------------------
// Error handling
// ---------------------------------------------------------------------------

struct ApiError(anyhow::Error);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let body = json!({ "error": self.0.to_string() });
        (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self { ApiError(err) }
}

impl From<std::io::Error> for ApiError {
    fn from(err: std::io::Error) -> Self { ApiError(anyhow::anyhow!("{err}")) }
}

impl From<serde_json::Error> for ApiError {
    fn from(err: serde_json::Error) -> Self { ApiError(anyhow::anyhow!("{err}")) }
}

type ApiResult<T> = std::result::Result<Json<T>, ApiError>;

// ---------------------------------------------------------------------------
// Health
// ---------------------------------------------------------------------------

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

// ---------------------------------------------------------------------------
// Workspaces
// ---------------------------------------------------------------------------

async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Vec<Workspace>> {
    let s = state.lock().await;
    Ok(Json(s.storage.list_workspaces()?))
}

async fn create_workspace(
    State(state): State<SharedState>,
    Json(workspace): Json<Workspace>,
) -> ApiResult<Workspace> {
    let s = state.lock().await;
    s.storage.create_workspace(&workspace)?;
    Ok(Json(workspace))
}

#[derive(Deserialize)]
struct WorkspaceId {
    id: String,
}

async fn get_workspace(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Option<Workspace>> {
    let s = state.lock().await;
    let all = s.storage.list_workspaces()?;
    Ok(Json(all.into_iter().find(|w| w.id == id)))
}

async fn delete_workspace(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    s.storage.delete_workspace(&id)?;
    Ok(Json(json!({ "deleted": id })))
}

// ---------------------------------------------------------------------------
// Model providers
// ---------------------------------------------------------------------------

async fn list_providers(State(state): State<SharedState>) -> ApiResult<Vec<RemoteModelProviderConfig>> {
    let s = state.lock().await;
    Ok(Json(s.load_providers()))
}

async fn add_provider(
    State(state): State<SharedState>,
    Json(config): Json<RemoteModelProviderConfig>,
) -> ApiResult<RemoteModelProviderConfig> {
    validate_provider_config(&config)?;
    let s = state.lock().await;
    let mut providers = s.load_providers();
    providers.retain(|p| p.id != config.id);
    providers.push(config.clone());
    s.save_providers(&providers)?;
    Ok(Json(config))
}

#[derive(Deserialize)]
struct ProviderId {
    id: String,
}

async fn get_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Option<RemoteModelProviderConfig>> {
    let s = state.lock().await;
    Ok(Json(s.load_providers().into_iter().find(|p| p.id == id)))
}

async fn delete_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let mut providers = s.load_providers();
    let before = providers.len();
    providers.retain(|p| p.id != id);
    if providers.len() == before {
        return Err(ApiError(anyhow::anyhow!("provider not found: {id}")));
    }
    s.save_providers(&providers)?;
    Ok(Json(json!({ "deleted": id })))
}

async fn test_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let config = {
        let s = state.lock().await;
        s.load_providers().into_iter().find(|p| p.id == id)
            .ok_or_else(|| ApiError(anyhow::anyhow!("provider not found: {id}")))?
    };
    let client = create_client(config)?;
    let health = client.health_check().await?;
    Ok(Json(json!({ "ok": health.ok, "message": health.message })))
}

async fn list_provider_models(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let config = {
        let s = state.lock().await;
        s.load_providers().into_iter().find(|p| p.id == id)
            .ok_or_else(|| ApiError(anyhow::anyhow!("provider not found: {id}")))?
    };
    let client = create_client(config)?;
    let models = client.list_models().await?;
    Ok(Json(json!({ "models": models })))
}

// ---------------------------------------------------------------------------
// Subagents
// ---------------------------------------------------------------------------

fn agents_dir(base_dir: &PathBuf) -> PathBuf {
    base_dir.join("subagents")
}

fn load_subagent_profiles(base_dir: &PathBuf) -> Vec<brainiak_subagents::SubagentProfile> {
    let dir = agents_dir(base_dir);
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![]; };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map_or(false, |ext| ext == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok().and_then(|s| serde_json::from_str(&s).ok()))
        .collect()
}

async fn list_subagents(State(state): State<SharedState>) -> ApiResult<Vec<brainiak_subagents::SubagentProfile>> {
    let s = state.lock().await;
    Ok(Json(load_subagent_profiles(&s.base_dir)))
}

#[derive(Deserialize)]
struct CreateSubagentRequest {
    profile: String,
    provider: String,
    workspace: String,
    #[serde(default)]
    install: bool,
}

async fn create_subagent(
    State(state): State<SharedState>,
    Json(req): Json<CreateSubagentRequest>,
) -> ApiResult<brainiak_subagents::SubagentProfile> {
    let s = state.lock().await;
    let profile = brainiak_subagents::generate_profile(
        &req.profile,
        &req.provider,
        &req.workspace,
        brainiak_subagents::ModelStrategy::PreferFreeOrIncluded,
    );
    let dir = agents_dir(&s.base_dir);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.json", profile.id));
    brainiak_subagents::save_profile(path.to_str().unwrap_or_default(), &profile)?;

    if req.install {
        let ws_roots = s.storage.list_workspaces()?;
        if let Some(ws) = ws_roots.iter().find(|w| w.id == req.workspace) {
            if let Some(root) = ws.roots.first() {
                brainiak_subagents::install_profile(&profile, std::path::Path::new(root), false)?;
            }
        }
    }

    Ok(Json(profile))
}

// ---------------------------------------------------------------------------
// Context (MCP)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct PrepareContextRequest {
    workspace_id: String,
    task: String,
}

async fn prepare_context(
    State(state): State<SharedState>,
    Json(req): Json<PrepareContextRequest>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let idx_path = s.base_dir.join("workspaces").join(&req.workspace_id).join("index.json");
    let index = if idx_path.exists() {
        let raw = std::fs::read_to_string(idx_path)?;
        let val: Value = serde_json::from_str(&raw)?;
        serde_json::from_value(val["index"].clone()).unwrap_or_default()
    } else {
        brainiak_indexer::IndexOutput::default()
    };
    let tool_req = brainiak_core::ToolRequest {
        workspace_id: req.workspace_id.clone(),
        tool: "prepare_context_pack".to_string(),
        args: json!({
            "task": req.task,
            "memory_path": s.base_dir.join("workspaces").join(&req.workspace_id).join("memory.json").to_string_lossy()
        }),
        request_id: Uuid::new_v4().to_string(),
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, &index)?;
    Ok(Json(resp.output))
}

// ---------------------------------------------------------------------------
// Backup
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct BackupRequest {
    workspace_id: String,
}

async fn run_backup(
    State(state): State<SharedState>,
    Json(req): Json<BackupRequest>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let key_path = s.base_dir.join("secrets").join("backup.key");
    let key = brainiak_backup::load_or_create_backup_key(&key_path)?;
    let nonce = brainiak_backup::generate_nonce();
    let ws_memory = s.base_dir.join("workspaces").join(&req.workspace_id).join("memory.json");
    let payload = std::fs::read(ws_memory).unwrap_or_else(|_| b"{}".to_vec());
    let (manifest, encrypted) = brainiak_backup::create_backup_payload(&req.workspace_id, &payload, &key, &nonce)?;
    let blob = brainiak_backup::export_encrypted_base64(&encrypted);
    let backup_dir = s.base_dir.join("backups");
    std::fs::create_dir_all(&backup_dir)?;
    let save = serde_json::to_vec_pretty(&json!({ "manifest": manifest, "payload": blob }))?;
    // Uniquely-named archive (preserves history).
    std::fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
    // Latest-pointer so CLI restore finds it without specifying a backup ID.
    std::fs::write(backup_dir.join(format!("{}_latest.json", req.workspace_id)), &save)?;
    Ok(Json(json!({ "backup_id": manifest.id, "workspace": req.workspace_id })))
}

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct AuditQuery {
    workspace_id: Option<String>,
}

async fn list_audit_events(
    State(state): State<SharedState>,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let workspace_id = q.workspace_id.as_deref().unwrap_or("");
    let events = if workspace_id.is_empty() {
        // Return last 200 events across all workspaces, sorted by time descending.
        let workspaces = s.storage.list_workspaces()?;
        let mut all = Vec::new();
        for ws in &workspaces {
            let mut evs = s.storage.list_audit_events(&ws.id, 200).unwrap_or_default();
            all.append(&mut evs);
        }
        all.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        all.truncate(200);
        all
    } else {
        s.storage.list_audit_events(workspace_id, 200)?
    };
    let count = events.len();
    Ok(Json(json!({ "events": events, "count": count })))
}

// ---------------------------------------------------------------------------
// App router
// ---------------------------------------------------------------------------

/// Build the Axum router with CORS and Bearer-token auth middleware.
pub fn build_router(state: SharedState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:5173".parse::<HeaderValue>().unwrap(),
            "http://localhost:4173".parse::<HeaderValue>().unwrap(),
            "http://localhost:3000".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:5173".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:4173".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:3000".parse::<HeaderValue>().unwrap(),
        ])
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::PUT, Method::OPTIONS])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
        ]);

    Router::new()
        // Health (public — not behind auth)
        .route("/api/v1/health", get(health))
        // Workspaces
        .route("/api/v1/workspaces", get(list_workspaces))
        .route("/api/v1/workspaces", post(create_workspace))
        .route("/api/v1/workspaces/:id", get(get_workspace))
        .route("/api/v1/workspaces/:id", delete(delete_workspace))
        // Model providers
        .route("/api/v1/providers", get(list_providers))
        .route("/api/v1/providers", post(add_provider))
        .route("/api/v1/providers/:id", get(get_provider))
        .route("/api/v1/providers/:id", delete(delete_provider))
        .route("/api/v1/providers/:id/test", post(test_provider))
        .route("/api/v1/providers/:id/models", get(list_provider_models))
        // Subagents
        .route("/api/v1/subagents", get(list_subagents))
        .route("/api/v1/subagents", post(create_subagent))
        // Context
        .route("/api/v1/context/prepare", post(prepare_context))
        // Backup
        .route("/api/v1/backup/run", post(run_backup))
        // Audit
        .route("/api/v1/audit", get(list_audit_events))
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .layer(cors)
        .with_state(state)
}

/// Start the API server on the given address.
/// Prints the API key to stderr so the CLI operator can configure clients.
pub async fn serve(state: SharedState, addr: &str) -> Result<()> {
    let key = state.lock().await.api_key.clone();
    eprintln!("brainiak-api: listening on http://{addr}");
    eprintln!("brainiak-api: API key = {key}");
    eprintln!("brainiak-api: pass 'Authorization: Bearer <key>' on every request except /health");
    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    /// Creates a shared test state and returns it along with the API key.
    /// The TempDir must be kept alive (stored in a `_dir` binding) so the
    /// underlying directory is not deleted before the test finishes.
    async fn test_state() -> (SharedState, String, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::new(dir.path().to_path_buf()).expect("AppState");
        let key = state.api_key.clone();
        (Arc::new(Mutex::new(state)), key, dir)
    }

    fn bearer(key: &str) -> String {
        format!("Bearer {key}")
    }

    #[tokio::test]
    async fn health_returns_ok_without_auth() {
        let (state, _key, _dir) = test_state().await;
        let app = build_router(state);
        // Health should be public — no Authorization header
        let req = Request::builder()
            .uri("/api/v1/health")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn protected_route_requires_auth() {
        let (state, _key, _dir) = test_state().await;
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/workspaces")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn wrong_token_returns_unauthorized() {
        let (state, _key, _dir) = test_state().await;
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/workspaces")
            .header("authorization", "Bearer wrong-token")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn list_workspaces_empty() {
        let (state, key, _dir) = test_state().await;
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/workspaces")
            .header("authorization", bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(val.as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn list_providers_empty() {
        let (state, key, _dir) = test_state().await;
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/providers")
            .header("authorization", bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(val.as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn add_then_list_provider() {
        use brainiak_core::{ModelProviderKind, RemoteModelProviderConfig};
        use chrono::Utc;
        let (state, key, _dir) = test_state().await;
        let app = build_router(state.clone());
        let config = RemoteModelProviderConfig {
            id: "test-prov".to_string(),
            kind: ModelProviderKind::OpenAiCompatible,
            base_url: "http://localhost:8000/v1".to_string(),
            chat_path: String::new(),
            models_path: None,
            api_key_secret_ref: None,
            default_model: None,
            supports_tool_calls: false,
            supports_streaming: false,
            supports_json_mode: false,
            extra_headers: vec![],
            created_at: Utc::now(),
        };
        let body_bytes = serde_json::to_vec(&config).unwrap();
        let add_req = Request::builder()
            .method("POST")
            .uri("/api/v1/providers")
            .header("content-type", "application/json")
            .header("authorization", bearer(&key))
            .body(Body::from(body_bytes))
            .unwrap();
        let add_resp = app.oneshot(add_req).await.unwrap();
        assert_eq!(add_resp.status(), StatusCode::OK);

        let app2 = build_router(state);
        let list_req = Request::builder()
            .uri("/api/v1/providers")
            .header("authorization", bearer(&key))
            .body(Body::empty())
            .unwrap();
        let list_resp = app2.oneshot(list_req).await.unwrap();
        let list_body = axum::body::to_bytes(list_resp.into_body(), 65536).await.unwrap();
        let providers: Vec<serde_json::Value> = serde_json::from_slice(&list_body).unwrap();
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0]["id"].as_str().unwrap(), "test-prov");
    }
}
