use anyhow::Result;
use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderValue, Method, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Json, Response},
    routing::{get, post},
};
use base64::Engine as _;
use brainiak_core::{RemoteModelProviderConfig, Workspace};
use brainiak_memory::{
    hybrid_search_episodes, record_event_db, search_workspace_memory_db,
    store_episode_embedding,
};
use brainiak_models::{create_client, validate_provider_config, EmbeddingRequest};
use brainiak_storage::{Storage, StoredModelProvider};
use chrono::Utc;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    num::NonZeroU32,
    path::PathBuf,
    sync::Arc,
};
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Rate limiter type alias
// ---------------------------------------------------------------------------

/// Per-IP token-bucket rate limiter (governor crate).
/// Key is the client IP string extracted from request headers.
type IpRateLimiter = DefaultKeyedRateLimiter<String>;

/// Default: 100 requests per minute per IP.
const RATE_LIMIT_PER_MINUTE: u32 = 100;

// ---------------------------------------------------------------------------
// Shared application state
// ---------------------------------------------------------------------------

pub struct AppState {
    pub storage: Storage,
    pub base_dir: PathBuf,
    /// Auto-generated API key stored in SQLite config.
    /// Required in `Authorization: Bearer <key>` for all routes except /health.
    pub api_key: String,
    /// Per-IP token-bucket rate limiter.
    pub rate_limiter: Arc<IpRateLimiter>,
}

pub type SharedState = Arc<Mutex<AppState>>;

impl AppState {
    pub fn new(base_dir: PathBuf) -> Result<Self> {
        let db_path = base_dir.join("auth.db");
        let storage = Storage::open(
            db_path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("invalid db path"))?,
        )?;
        let api_key = Self::load_or_create_api_key(&storage)?;
        let rate_limiter = Arc::new(RateLimiter::keyed(
            Quota::per_minute(NonZeroU32::new(RATE_LIMIT_PER_MINUTE).unwrap()),
        ));
        Ok(Self {
            storage,
            base_dir,
            api_key,
            rate_limiter,
        })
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

}

// ---------------------------------------------------------------------------
// Provider ↔ storage conversion helpers
// ---------------------------------------------------------------------------

/// Serialize a `RemoteModelProviderConfig` into a storage row.
/// The full config is preserved in `config_json` so no fields are lost.
fn config_to_stored(config: &RemoteModelProviderConfig) -> StoredModelProvider {
    let kind_str = serde_json::to_string(&config.kind)
        .unwrap_or_default()
        .trim_matches('"')
        .to_string();
    StoredModelProvider {
        id: config.id.clone(),
        kind: kind_str,
        base_url: config.base_url.clone(),
        chat_path: config.chat_path.clone(),
        models_path: config.models_path.clone(),
        api_key_secret_ref: config.api_key_secret_ref.clone(),
        default_model: config.default_model.clone(),
        config_json: serde_json::to_string(config).unwrap_or_default(),
        created_at: config.created_at.to_rfc3339(),
        updated_at: Utc::now().to_rfc3339(),
    }
}

/// Deserialize a storage row back into a `RemoteModelProviderConfig`.
fn stored_to_config(stored: &StoredModelProvider) -> Option<RemoteModelProviderConfig> {
    serde_json::from_str(&stored.config_json).ok()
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
// Rate-limit middleware
// ---------------------------------------------------------------------------

/// Per-IP token-bucket rate limiting (100 req/min by default).
/// The `/api/v1/health` endpoint is exempt so load balancers can probe freely.
async fn rate_limit_middleware(
    State(state): State<SharedState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    // Health is always exempt.
    if req.uri().path() == "/api/v1/health" {
        return next.run(req).await;
    }

    // Extract client IP from standard proxy headers, or fall back to "unknown".
    let ip = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .or_else(|| {
            req.headers()
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
        })
        .unwrap_or("unknown")
        .to_string();

    // Clone the Arc so we release the Mutex before calling next.
    let limiter = {
        let s = state.lock().await;
        s.rate_limiter.clone()
    };

    if limiter.check_key(&ip).is_err() {
        let body = json!({
            "error": "rate limit exceeded",
            "retry_after_seconds": 60
        });
        return (StatusCode::TOO_MANY_REQUESTS, Json(body)).into_response();
    }

    next.run(req).await
}

struct ApiError(anyhow::Error);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let body = json!({ "error": self.0.to_string() });
        (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        ApiError(err)
    }
}

impl From<std::io::Error> for ApiError {
    fn from(err: std::io::Error) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(err: serde_json::Error) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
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

async fn list_providers(
    State(state): State<SharedState>,
) -> ApiResult<Vec<RemoteModelProviderConfig>> {
    let s = state.lock().await;
    let providers: Vec<RemoteModelProviderConfig> = s
        .storage
        .list_model_providers()?
        .iter()
        .filter_map(stored_to_config)
        .collect();
    Ok(Json(providers))
}

async fn add_provider(
    State(state): State<SharedState>,
    Json(config): Json<RemoteModelProviderConfig>,
) -> ApiResult<RemoteModelProviderConfig> {
    validate_provider_config(&config)?;
    let s = state.lock().await;
    s.storage.save_model_provider(&config_to_stored(&config))?;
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
    Ok(Json(s.storage.get_model_provider(&id)?.as_ref().and_then(stored_to_config)))
}

async fn delete_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    if s.storage.get_model_provider(&id)?.is_none() {
        return Err(ApiError(anyhow::anyhow!("provider not found: {id}")));
    }
    s.storage.delete_model_provider(&id)?;
    Ok(Json(json!({ "deleted": id })))
}

async fn test_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let config = {
        let s = state.lock().await;
        s.storage
            .get_model_provider(&id)?
            .as_ref()
            .and_then(stored_to_config)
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
        s.storage
            .get_model_provider(&id)?
            .as_ref()
            .and_then(stored_to_config)
            .ok_or_else(|| ApiError(anyhow::anyhow!("provider not found: {id}")))?
    };
    let client = create_client(config)?;
    let models = client.list_models().await?;
    Ok(Json(json!({ "models": models })))
}

// ---------------------------------------------------------------------------
// Subagents
// ---------------------------------------------------------------------------

async fn list_subagents(
    State(state): State<SharedState>,
) -> ApiResult<Vec<brainiak_subagents::SubagentProfile>> {
    let s = state.lock().await;
    let stored = s.storage.list_all_subagent_profiles()?;
    let profiles: Vec<brainiak_subagents::SubagentProfile> = stored
        .iter()
        .filter_map(|sp| serde_json::from_str(&sp.profile_json).ok())
        .collect();
    Ok(Json(profiles))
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
    let now = Utc::now().to_rfc3339();
    let profile_json = serde_json::to_string(&profile)?;
    s.storage.save_subagent_profile(&brainiak_storage::StoredSubagentProfile {
        id: profile.id.clone(),
        provider_kind: req.provider.clone(),
        workspace_id: req.workspace.clone(),
        profile_json,
        created_at: now.clone(),
        updated_at: now,
    })?;

    if req.install {
        let ws_roots = s.storage.list_workspaces()?;
        if let Some(ws) = ws_roots.iter().find(|w| w.id == req.workspace)
            && let Some(root) = ws.roots.first()
        {
            brainiak_subagents::install_profile(&profile, std::path::Path::new(root), false)?;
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
    let idx_path = s
        .base_dir
        .join("workspaces")
        .join(&req.workspace_id)
        .join("index.json");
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
            "memory_path": s.base_dir.join("workspaces").join(&req.workspace_id).join("memory.json").to_string_lossy(),
            "db_path": s.base_dir.join("auth.db").to_string_lossy()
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
    let ws_memory = s
        .base_dir
        .join("workspaces")
        .join(&req.workspace_id)
        .join("memory.json");
    let payload = std::fs::read(ws_memory).unwrap_or_else(|_| b"{}".to_vec());
    let (manifest, encrypted) =
        brainiak_backup::create_backup_payload(&req.workspace_id, &payload, &key, &nonce)?;
    let blob = brainiak_backup::export_encrypted_base64(&encrypted);
    let backup_dir = s.base_dir.join("backups");
    std::fs::create_dir_all(&backup_dir)?;
    let save = serde_json::to_vec_pretty(&json!({ "manifest": manifest, "payload": blob }))?;
    // Uniquely-named archive (preserves history).
    std::fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
    // Latest-pointer so CLI restore finds it without specifying a backup ID.
    std::fs::write(
        backup_dir.join(format!("{}_latest.json", req.workspace_id)),
        &save,
    )?;
    Ok(Json(
        json!({ "backup_id": manifest.id, "workspace": req.workspace_id }),
    ))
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
// Memory
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct MemoryWorkspaceId {
    workspace_id: String,
}

#[derive(Deserialize)]
struct MemorySearchQuery {
    q: Option<String>,
    #[serde(default = "default_memory_limit")]
    limit: usize,
}

fn default_memory_limit() -> usize {
    50
}

async fn list_memory_episodes(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
    Query(q): Query<MemorySearchQuery>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let db_path = s
        .base_dir
        .join("auth.db")
        .to_string_lossy()
        .into_owned();
    let query = q.q.as_deref().unwrap_or("");
    let episodes = search_workspace_memory_db(&db_path, &workspace_id, query, q.limit)?;
    Ok(Json(json!({ "episodes": episodes, "count": episodes.len() })))
}

#[derive(Deserialize)]
struct RecordMemoryRequest {
    content: String,
    #[serde(default = "default_event_type")]
    event_type: String,
    #[serde(default = "default_sensitivity")]
    sensitivity: String,
}

fn default_event_type() -> String {
    "agent.event".to_string()
}

fn default_sensitivity() -> String {
    "internal".to_string()
}

async fn record_memory(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
    Json(req): Json<RecordMemoryRequest>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let db_path = s
        .base_dir
        .join("auth.db")
        .to_string_lossy()
        .into_owned();
    let id = record_event_db(
        &db_path,
        &workspace_id,
        &req.event_type,
        "api",
        json!({"content": req.content}),
        &req.sensitivity,
    )?;
    Ok(Json(json!({ "event_id": id, "workspace_id": workspace_id })))
}

// ---------------------------------------------------------------------------
// Embedding configuration
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct EmbeddingConfigRequest {
    provider_id: String,
    model: String,
}

async fn configure_embedding(
    State(state): State<SharedState>,
    Json(req): Json<EmbeddingConfigRequest>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    s.storage.set_embedding_provider_id(&req.provider_id)?;
    s.storage.set_embedding_model(&req.model)?;
    Ok(Json(json!({
        "ok": true,
        "provider_id": req.provider_id,
        "model": req.model
    })))
}

/// Compute and store embeddings for all episodes in a workspace that don't yet
/// have one. Uses the configured embedding provider from `app_config`.
async fn embed_workspace_memory(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
) -> ApiResult<Value> {
    // Resolve the configured embedding provider.
    let (db_path, provider_config, embedding_model) = {
        let s = state.lock().await;
        let db_path = s.base_dir.join("auth.db").to_string_lossy().into_owned();
        let provider_id = s.storage.get_embedding_provider_id()?.ok_or_else(|| {
            ApiError(anyhow::anyhow!(
                "no embedding provider configured — POST /api/v1/embedding/configure first"
            ))
        })?;
        let embedding_model = s
            .storage
            .get_embedding_model()?
            .unwrap_or_else(|| "nomic-embed-text".to_string());
        let config = s
            .storage
            .get_model_provider(&provider_id)?
            .as_ref()
            .and_then(stored_to_config)
            .ok_or_else(|| {
                ApiError(anyhow::anyhow!(
                    "embedding provider '{provider_id}' not configured — add it via POST /api/v1/providers"
                ))
            })?;
        (db_path, config, embedding_model)
    };

    let client = create_client(provider_config)?;

    // Load episodes that have no embedding yet.
    let all_episodes = hybrid_search_episodes(&db_path, &workspace_id, "", None, 1000)?;
    let unembedded: Vec<_> = all_episodes
        .into_iter()
        .map(|se| se.episode)
        .collect();

    if unembedded.is_empty() {
        return Ok(Json(json!({ "embedded": 0, "workspace_id": workspace_id })));
    }

    // Embed in batches of 32 to stay within provider limits.
    let batch_size = 32usize;
    let mut embedded = 0usize;

    for batch in unembedded.chunks(batch_size) {
        let texts: Vec<String> = batch
            .iter()
            .map(|ep| format!("{} {}", ep.title, ep.summary))
            .collect();
        let req = EmbeddingRequest {
            model: embedding_model.clone(),
            input: texts,
        };
        let resp = client.embed(req).await?;
        for (ep, emb) in batch.iter().zip(resp.embeddings.iter()) {
            store_episode_embedding(&db_path, &ep.id, emb, &embedding_model)?;
            embedded += 1;
        }
    }

    Ok(Json(json!({ "embedded": embedded, "workspace_id": workspace_id })))
}

// ---------------------------------------------------------------------------
// Graph
// ---------------------------------------------------------------------------

async fn get_graph(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let nodes = s.storage.query_graph_nodes(&id, None)?;
    let edges = s.storage.query_graph_edges(&id, None)?;
    let nodes_json: Vec<Value> = nodes
        .iter()
        .map(|n| {
            let edge_count = edges.iter().filter(|e| e.source_id == n.id).count();
            json!({
                "id": n.id,
                "label": n.label,
                "kind": n.kind,
                "path": n.path,
                "edge_count": edge_count,
            })
        })
        .collect();
    let edges_json: Vec<Value> = edges
        .iter()
        .map(|e| {
            json!({
                "from": e.source_id,
                "to": e.target_id,
                "kind": e.kind,
                "weight": e.weight,
            })
        })
        .collect();
    Ok(Json(json!({
        "workspace_id": id,
        "nodes": nodes_json,
        "edges": edges_json,
    })))
}

// ---------------------------------------------------------------------------
// Workspace orientation
// ---------------------------------------------------------------------------

async fn get_orientation(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let idx_path = s
        .base_dir
        .join("workspaces")
        .join(&id)
        .join("index.json");
    let index = if idx_path.exists() {
        let raw = std::fs::read_to_string(&idx_path)?;
        let val: Value = serde_json::from_str(&raw)?;
        serde_json::from_value(val["index"].clone()).unwrap_or_default()
    } else {
        brainiak_indexer::IndexOutput::default()
    };
    let tool_req = brainiak_core::ToolRequest {
        workspace_id: id.clone(),
        tool: "get_workspace_orientation".to_string(),
        args: json!({}),
        request_id: Uuid::new_v4().to_string(),
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, &index)?;
    Ok(Json(resp.output))
}

// ---------------------------------------------------------------------------
// Backup list / restore
// ---------------------------------------------------------------------------

async fn list_backups(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let backup_dir = s.base_dir.join("backups");
    let mut backups: Vec<Value> = vec![];
    if backup_dir.exists() && let Ok(entries) = std::fs::read_dir(&backup_dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                if name.starts_with(id.as_str())
                    && name.ends_with(".json")
                    && !name.ends_with("_latest.json")
                    && let Ok(raw) = std::fs::read_to_string(&path)
                    && let Ok(val) = serde_json::from_str::<Value>(&raw)
                    && let Some(manifest) = val.get("manifest")
                {
                    backups.push(manifest.clone());
                }
            }
        }
    backups.sort_by(|a, b| {
        let a = a["created_at"].as_str().unwrap_or("");
        let b = b["created_at"].as_str().unwrap_or("");
        b.cmp(a)
    });
    let count = backups.len();
    Ok(Json(json!({
        "backups": backups,
        "count": count,
        "workspace_id": id
    })))
}

#[derive(Deserialize)]
struct RestoreBackupRequest {
    backup_id: Option<String>,
}

async fn restore_backup(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
    Json(req): Json<RestoreBackupRequest>,
) -> ApiResult<Value> {
    let s = state.lock().await;
    let backup_dir = s.base_dir.join("backups");
    let backup_file = if let Some(ref backup_id) = req.backup_id {
        backup_dir.join(format!("{backup_id}.json"))
    } else {
        backup_dir.join(format!("{id}_latest.json"))
    };
    if !backup_file.exists() {
        return Err(ApiError(anyhow::anyhow!("backup file not found")));
    }
    let raw = std::fs::read_to_string(&backup_file)?;
    let val: Value = serde_json::from_str(&raw)?;
    let payload_b64 = val["payload"]
        .as_str()
        .ok_or_else(|| ApiError(anyhow::anyhow!("invalid backup: missing payload")))?;
    let manifest: brainiak_backup::BackupManifest =
        serde_json::from_value(val["manifest"].clone())
            .map_err(|e| ApiError(anyhow::anyhow!("invalid backup manifest: {e}")))?;
    let key_path = s.base_dir.join("secrets").join("backup.key");
    let key = brainiak_backup::load_or_create_backup_key(&key_path)?;
    let encrypted = brainiak_backup::import_encrypted_base64(payload_b64)?;
    let restored = brainiak_backup::restore_with_manifest(&manifest, &encrypted, &key)?;
    let ws_memory_dir = s.base_dir.join("workspaces").join(&id);
    std::fs::create_dir_all(&ws_memory_dir)?;
    std::fs::write(ws_memory_dir.join("memory.json"), &restored)?;
    Ok(Json(json!({
        "restored": true,
        "workspace_id": id,
        "backup_id": manifest.id,
        "bytes": restored.len(),
    })))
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
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::DELETE,
            Method::PUT,
            Method::OPTIONS,
        ])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
        ]);

    Router::new()
        // Health (public — not behind auth)
        .route("/api/v1/health", get(health))
        // Workspaces
        .route(
            "/api/v1/workspaces",
            get(list_workspaces).post(create_workspace),
        )
        .route(
            "/api/v1/workspaces/{id}",
            get(get_workspace).delete(delete_workspace),
        )
        // Model providers
        .route("/api/v1/providers", get(list_providers).post(add_provider))
        .route(
            "/api/v1/providers/{id}",
            get(get_provider).delete(delete_provider),
        )
        .route("/api/v1/providers/{id}/test", post(test_provider))
        .route("/api/v1/providers/{id}/models", get(list_provider_models))
        // Subagents
        .route(
            "/api/v1/subagents",
            get(list_subagents).post(create_subagent),
        )
        // Context
        .route("/api/v1/context/prepare", post(prepare_context))
        .route("/api/v1/context/orientation/{id}", get(get_orientation))
        // Graph
        .route("/api/v1/graph/{id}", get(get_graph))
        // Backup
        .route("/api/v1/backup/run", post(run_backup))
        .route("/api/v1/backup/{id}/list", get(list_backups))
        .route("/api/v1/backup/{id}/restore", post(restore_backup))
        // Audit
        .route("/api/v1/audit", get(list_audit_events))
        // Memory
        .route(
            "/api/v1/memory/{workspace_id}/episodes",
            get(list_memory_episodes),
        )
        .route(
            "/api/v1/memory/{workspace_id}/record",
            post(record_memory),
        )
        .route(
            "/api/v1/memory/{workspace_id}/embed",
            post(embed_workspace_memory),
        )
        // Embedding configuration
        .route("/api/v1/embedding/configure", post(configure_embedding))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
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
            embed_path: String::new(),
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
        let list_body = axum::body::to_bytes(list_resp.into_body(), 65536)
            .await
            .unwrap();
        let providers: Vec<serde_json::Value> = serde_json::from_slice(&list_body).unwrap();
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0]["id"].as_str().unwrap(), "test-prov");
    }
}
