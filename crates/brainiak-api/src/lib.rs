mod enricher;
mod pool;

use anyhow::Result;
use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State},
    http::{Method, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Json, Response},
    routing::{delete, get, post, put},
};
use base64::Engine as _;
use brainiak_app_service::AppService;
use brainiak_auth::{hash_password, verify_password};
use brainiak_core::{RemoteModelProviderConfig, Workspace};
use brainiak_local_models::RuntimeLoadRequest;
use brainiak_local_models::provider_catalog::ProviderSelection;
use brainiak_local_models::stack::{ModelStackManager, StackActivationReport, StackResourceBudget};
use brainiak_memory::{
    add_fact_db, find_duplicate_facts_db, get_session_facts_db, hybrid_search_episodes,
    list_sessions_db, load_graph_db, merge_duplicate_facts_db, record_event_db,
    search_workspace_memory_db, store_episode_embedding,
};
use brainiak_models::{
    AcceleratorPreference, ArtifactFile, ArtifactSource, BrainiakRole, EmbeddingRequest,
    HardwareProfiler, InstallError, InstallRequest, LoadPolicy, ModelFormat, ModelInstaller,
    ModelPreset, ModelProgressBus, ModelProgressKind, ModelRecipe, ProgressDetails,
    RecommendationRequest, RoleBinding, SystemHardwareProfiler, create_client,
    default_model_catalog, recommend_models, validate_provider_config,
};
use brainiak_storage::{
    InstalledModelState, Storage, StoredModelProvider, provider_config_to_stored,
    stored_to_provider_config,
};
use chrono::Utc;
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Digest as _;
use std::{collections::HashMap, num::NonZeroU32, path::PathBuf, sync::Arc};
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_status::SetStatus;
use uuid::Uuid;

use crate::pool::DbPool;
use std::ops::Deref;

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
    pub pool: DbPool,
    pub base_dir: PathBuf,
    /// Auto-generated API key stored in SQLite config.
    /// Required in `Authorization: Bearer <key>` for all routes except /health.
    pub api_key: String,
    /// Per-IP token-bucket rate limiter.
    pub rate_limiter: Arc<IpRateLimiter>,
    pub stack_managers: Arc<
        tokio::sync::Mutex<
            HashMap<String, brainiak_local_models::stack::ModelStackManager<ApiStackRuntime>>,
        >,
    >,
    pub model_progress: ModelProgressBus,
    pub model_operations: Arc<tokio::sync::Mutex<HashMap<String, Value>>>,
    /// Serialized `GET /graph/{ws}` responses keyed by workspace id.
    /// The graph endpoint serializes 10k+ nodes/edges per call; serving the
    /// cached JSON makes repeat dashboard loads instant. Invalidated by
    /// `invalidate_graph_cache` whenever the graph tables are rebuilt.
    pub graph_cache: Arc<std::sync::Mutex<HashMap<String, CachedGraph>>>,
}

/// Cached graph payload for one workspace, with an explicit generation id.
#[derive(Clone)]
pub struct CachedGraph {
    pub generation: u64,
    pub body: Value,
}

/// Shared application state — `Arc<AppState>` is `Sync` because `DbPool` is `Sync`.
///
/// Previously this was `Arc<Mutex<AppState>>` (UX-5301), but that serialized
/// all requests.  Now each request acquires its own `Storage` from the r2d2
/// connection pool, so concurrent requests use separate connections.
pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(base_dir: PathBuf) -> Result<Self> {
        let db_path = base_dir.join("auth.db");
        let db_path_str = db_path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("invalid db path"))?;
        let pool = crate::pool::create_pool(db_path_str)
            .map_err(|e| anyhow::anyhow!("failed to create pool: {e}"))?;
        // Get a connection to load/create the API key
        let storage = pool.get().map_err(|e| anyhow::anyhow!("pool error: {e}"))?;
        let api_key = load_or_create_api_key(&storage, &base_dir)?;
        let rate_limiter = Arc::new(RateLimiter::keyed(Quota::per_minute(
            NonZeroU32::new(RATE_LIMIT_PER_MINUTE)
                .expect("RATE_LIMIT_PER_MINUTE is a non-zero const"),
        )));
        Ok(Self {
            pool,
            base_dir,
            api_key,
            rate_limiter,
            stack_managers: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            model_progress: ModelProgressBus::default(),
            model_operations: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            graph_cache: Arc::new(std::sync::Mutex::new(HashMap::new())),
        })
    }

    /// Acquire a `Storage` connection from the pool.
    pub fn get_storage(
        &self,
    ) -> std::result::Result<impl Deref<Target = Storage> + '_, brainiak_storage::StorageError>
    {
        self.pool
            .get()
            .map_err(|e| brainiak_storage::StorageError::ConnectionFailed(e.to_string()))
    }
}

#[derive(Clone, Copy, Default)]
pub struct ApiStackRuntime;

#[async_trait::async_trait]
impl brainiak_local_models::LocalModelRuntime for ApiStackRuntime {
    async fn load(
        &self,
        request: RuntimeLoadRequest,
    ) -> std::result::Result<
        brainiak_local_models::RuntimeSessionMetadata,
        brainiak_local_models::RuntimeError,
    > {
        Err(brainiak_local_models::RuntimeError::UnsupportedFeature(
            format!(
                "runtime '{}' is not available in this API build; enable and provision the declared backend",
                request.recipe.runtime.name
            ),
        ))
    }

    async fn unload(
        &self,
        _session: &brainiak_local_models::RuntimeSessionMetadata,
    ) -> std::result::Result<(), brainiak_local_models::RuntimeError> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Provider ↔ storage conversion helpers
// ---------------------------------------------------------------------------

/// Serialize a `RemoteModelProviderConfig` into a storage row.
/// The full config is preserved in `config_json` so no fields are lost.
fn config_to_stored(config: &RemoteModelProviderConfig) -> StoredModelProvider {
    provider_config_to_stored(config)
}

/// Deserialize a storage row back into a `RemoteModelProviderConfig`.
fn stored_to_config(stored: &StoredModelProvider) -> Option<RemoteModelProviderConfig> {
    stored_to_provider_config(stored)
}

/// Generates a cryptographically random URL-safe base64 API key (256 bits).
fn generate_api_key() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Load (or create) the encryption key used to protect the global API key at
/// rest. Stored as a base64 32-byte key in `~/.brainiak/secrets/api.key` with
/// owner-only permissions — never inside SQLite (mirrors backup.key).
fn load_or_create_api_encryption_key(base_dir: &std::path::Path) -> Result<[u8; 32]> {
    let key_path = base_dir.join("secrets").join("api.key");
    if key_path.exists() {
        let b64 = std::fs::read_to_string(&key_path)?.trim().to_string();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| anyhow::anyhow!("invalid api.key: {e}"))?;
        let arr: [u8; 32] = bytes
            .try_into()
            .map_err(|_| anyhow::anyhow!("api.key must be 32 bytes"))?;
        return Ok(arr);
    }
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &key_path,
        base64::engine::general_purpose::STANDARD.encode(key),
    )?;
    // Restrict to owner-only on all platforms.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("icacls")
            .args([
                key_path.to_string_lossy().to_string(),
                "/inheritance:r".to_string(),
                "/grant:r".to_string(),
                format!("{}:R", whoami()),
            ])
            .status();
    }
    Ok(key)
}

#[cfg(windows)]
fn whoami() -> String {
    std::env::var("USERNAME").unwrap_or_else(|_| "Users".to_string())
}

/// Load or create the global API key, storing it ENCRYPTED at rest.
///
/// The key is encrypted with AES-256-GCM using a key derived from
/// `~/.brainiak/secrets/api.key` (owner-only). The ciphertext + nonce are
/// stored in `app_config` under `api_key_enc` / `api_key_nonce`. This closes
/// V-HIGH-002: a filesystem read of `auth.db` no longer exposes the key.
pub fn load_or_create_api_key(storage: &Storage, base_dir: &std::path::Path) -> Result<String> {
    // Fast path: already encrypted.
    if let Some(enc) = storage.get_config("api_key_enc")? {
        let nonce_b64 = storage
            .get_config("api_key_nonce")?
            .ok_or_else(|| anyhow::anyhow!("api_key_nonce missing"))?;
        let key = load_or_create_api_encryption_key(base_dir)?;
        let nonce = base64::engine::general_purpose::STANDARD
            .decode(nonce_b64)
            .map_err(|e| anyhow::anyhow!("invalid nonce: {e}"))?;
        let ciphertext = base64::engine::general_purpose::STANDARD
            .decode(enc)
            .map_err(|e| anyhow::anyhow!("invalid ciphertext: {e}"))?;
        return brainiak_core::crypto::decrypt(&key, &nonce, &ciphertext)
            .map_err(|e| anyhow::anyhow!("failed to decrypt api key: {e}"));
    }

    // Legacy plaintext migration: if a plaintext key exists, encrypt it in place.
    if let Some(plain) = storage.get_config("api_key")? {
        let key = load_or_create_api_encryption_key(base_dir)?;
        let (nonce, ciphertext) = brainiak_core::crypto::encrypt(&key, &plain)
            .map_err(|e| anyhow::anyhow!("failed to encrypt api key: {e}"))?;
        storage.put_config(
            "api_key_enc",
            &base64::engine::general_purpose::STANDARD.encode(ciphertext),
        )?;
        storage.put_config(
            "api_key_nonce",
            &base64::engine::general_purpose::STANDARD.encode(nonce),
        )?;
        // Remove the plaintext row so it is no longer readable.
        storage.delete_config("api_key")?;
        return Ok(plain);
    }

    // Fresh key: generate, encrypt, store.
    let key = generate_api_key();
    let enc_key = load_or_create_api_encryption_key(base_dir)?;
    let (nonce, ciphertext) = brainiak_core::crypto::encrypt(&enc_key, &key)
        .map_err(|e| anyhow::anyhow!("failed to encrypt api key: {e}"))?;
    storage.put_config(
        "api_key_enc",
        &base64::engine::general_purpose::STANDARD.encode(ciphertext),
    )?;
    storage.put_config(
        "api_key_nonce",
        &base64::engine::general_purpose::STANDARD.encode(nonce),
    )?;
    Ok(key)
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
    // Health, local-key bootstrap, and non-API paths (static dashboard assets) are public.
    let path = req.uri().path();
    if path == "/api/v1/health" || path == "/api/v1/local-key" || !path.starts_with("/api/") {
        return next.run(req).await;
    }

    let provided = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();

    // Check global key first (fast path)
    let auth_ok = constant_time_eq(provided, &state.api_key);
    if auth_ok {
        return next.run(req).await;
    }

    // Check workspace-specific keys (slower, but only when global fails)
    let ws_auth_ok = match state.get_storage() {
        Ok(storage) => storage
            .list_workspaces()
            .ok()
            .map(|ws| {
                ws.iter().any(|w| {
                    storage
                        .get_workspace_api_key_hash(&w.id)
                        .ok()
                        .flatten()
                        .is_some_and(|h| constant_time_eq(provided, &h))
                })
            })
            .unwrap_or(false),
        Err(_) => false,
    };
    if ws_auth_ok {
        return next.run(req).await;
    }

    let body = json!({ "error": "unauthorized" });
    (StatusCode::UNAUTHORIZED, Json(body)).into_response()
}

// ---------------------------------------------------------------------------
// Rate-limit middleware
// ---------------------------------------------------------------------------

/// Trusted proxy configuration parsed from the `BRAINIAK_TRUSTED_PROXIES` env var.
#[derive(Debug, Clone)]
struct TrustedProxyConfig {
    proxies: Vec<String>,
}

impl TrustedProxyConfig {
    fn from_env() -> Self {
        let proxies = std::env::var("BRAINIAK_TRUSTED_PROXIES")
            .map(|v| {
                v.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Self { proxies }
    }

    #[allow(dead_code)]
    fn is_trusted(&self, ip: &str) -> bool {
        self.proxies.iter().any(|p| p == ip)
    }
}

/// Per-IP token-bucket rate limiting (100 req/min by default).
/// The `/api/v1/health` and `/api/v1/local-key` endpoints are exempt.
async fn rate_limit_middleware(
    State(state): State<SharedState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    // Health, local-key bootstrap, and non-API paths (static dashboard assets) are exempt.
    let path = req.uri().path();
    if path == "/api/v1/health" || path == "/api/v1/local-key" || !path.starts_with("/api/") {
        return next.run(req).await;
    }

    let trusted = TrustedProxyConfig::from_env();

    // Hardened client IP extraction:
    // 1. Read X-Forwarded-For only if BRAINIAK_TRUSTED_PROXIES is configured.
    // 2. If trusted proxies are configured, use the LAST entry in X-Forwarded-For
    //    (closest to the server, hardest for external attackers to spoof).
    // 3. Without trusted proxies, ignore X-Forwarded-For entirely and use connection info.
    let ip: String = if !trusted.proxies.is_empty() {
        req.headers()
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| {
                // Use the LAST entry to avoid spoofed prepend entries
                s.split(',').next_back().map(str::trim)
            })
            .unwrap_or("unknown")
            .to_string()
    } else {
        // No trusted proxies configured — ignore X-Forwarded-For to prevent spoofing.
        // Fall back to x-real-ip if present, otherwise "unknown".
        req.headers()
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("unknown")
            .to_string()
    };

    // Clone the Arc for the rate limiter.
    let limiter = state.rate_limiter.clone();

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

impl From<reqwest::Error> for ApiError {
    fn from(err: reqwest::Error) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
}

impl From<brainiak_storage::StorageError> for ApiError {
    fn from(err: brainiak_storage::StorageError) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
}

impl From<brainiak_memory::MemoryError> for ApiError {
    fn from(err: brainiak_memory::MemoryError) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
}

impl From<brainiak_indexer::IndexerError> for ApiError {
    fn from(err: brainiak_indexer::IndexerError) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
}

type ApiResult<T> = std::result::Result<Json<T>, ApiError>;

// ---------------------------------------------------------------------------
// Health
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Policies (Sprint 26)
// ---------------------------------------------------------------------------

async fn list_policies(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let policies = storage.list_policies()?;
    Ok(Json(json!({ "policies": policies })))
}

async fn create_policy(
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let policy = storage.create_policy(&body)?;
    Ok(Json(json!(policy)))
}

async fn update_policy(
    Path(id): Path<String>,
    State(state): State<SharedState>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let policy = storage.update_policy(&id, &body)?;
    Ok(Json(json!(policy)))
}

async fn delete_policy(
    Path(id): Path<String>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_policy(&id)?;
    Ok(Json(json!({ "deleted": true })))
}

#[derive(Deserialize)]
struct TestPolicyBody {
    tool_name: String,
    workspace_id: String,
}

async fn test_policy(
    State(_state): State<SharedState>,
    Json(body): Json<TestPolicyBody>,
) -> ApiResult<Value> {
    let decision = brainiak_policy::evaluate_tool(
        &body.tool_name,
        &body.workspace_id,
        &brainiak_policy::WorkspacePolicy::default(),
    );
    Ok(Json(json!({
        "tool_name": body.tool_name,
        "workspace_id": body.workspace_id,
        "matched_rule": format!("{:?}", decision.decision),
    })))
}

// ---------------------------------------------------------------------------
// Telemetry (Sprint 26)
// ---------------------------------------------------------------------------

async fn telemetry_status(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let enabled = storage.get_telemetry_enabled()?;
    let count = storage.count_telemetry_events()?;
    Ok(Json(
        json!({ "enabled": enabled, "events_collected": count }),
    ))
}

#[derive(Deserialize)]
struct TelemetryConfigBody {
    enabled: bool,
}

async fn telemetry_config(
    State(state): State<SharedState>,
    Json(body): Json<TelemetryConfigBody>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.set_telemetry_enabled(body.enabled)?;
    brainiak_telemetry::set_telemetry_enabled(body.enabled);
    Ok(Json(json!({ "enabled": body.enabled })))
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

async fn api_version() -> Json<Value> {
    const RELEASE: &str = env!("BRAINIAK_RELEASE");
    const BUILD: &str = env!("BRAINIAK_BUILD");
    const BUILT_AT: &str = env!("BRAINIAK_BUILT_AT");
    let build_num: u64 = BUILD.parse().unwrap_or(0);
    Json(json!({
        "release":      RELEASE,
        "build":        build_num,
        "build_string": format!("{RELEASE}+dev.{BUILD}"),
        "built_at":     BUILT_AT,
    }))
}

/// Public endpoint — returns current auth mode, whether auth is enabled, and any warnings.
/// No auth required to check security state.
async fn auth_status(State(state): State<SharedState>) -> Json<Value> {
    let auth_enabled = !state.api_key.is_empty();
    let mode = std::env::var("BRAINIAK_MODE").unwrap_or_else(|_| "local".to_string());
    let mut warnings: Vec<String> = Vec::new();

    if !auth_enabled {
        warnings
            .push("No API key configured. Set BRAINIAK_MCP_TOKEN or pass --api-key.".to_string());
    }
    if mode == "online" && !auth_enabled {
        warnings.push("CRITICAL: running in online mode without authentication.".to_string());
    }

    Json(json!({
        "mode": mode,
        "auth_enabled": auth_enabled,
        "warnings": warnings,
    }))
}

// ---------------------------------------------------------------------------
// Local-key bootstrap (no auth required — server only binds to 127.0.0.1
// so every caller is already a local process with equivalent access)
//
// SEC hardening: cross-origin browser requests are rejected unless the Origin
// is a loopback HTTP origin — this blocks DNS-rebinding pages and remote sites
// from silently reading the key. Same-origin/no-Origin (Tauri, curl) passes.
// ---------------------------------------------------------------------------

async fn local_key(
    State(state): State<SharedState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Value>, ApiError> {
    // Reject browser cross-origin calls: an Origin header that is present but
    // not a loopback HTTP(S) origin means a foreign site is attempting to read
    // the key (DNS rebinding / drive-by). Local dashboards either omit Origin
    // (Tauri/curl) or send http://localhost:*/http://127.0.0.1:*.
    if let Some(origin) = headers.get(axum::http::header::ORIGIN) {
        let origin = origin
            .to_str()
            .map_err(|_| ApiError(anyhow::anyhow!("invalid origin")))?;
        let loopback = origin.starts_with("http://localhost:")
            || origin.starts_with("http://127.0.0.1:")
            || origin.starts_with("https://localhost:")
            || origin.starts_with("https://127.0.0.1:");
        if !loopback {
            return Err(ApiError(anyhow::anyhow!(
                "cross-origin local-key access is not allowed"
            )));
        }
    }
    let key = state.api_key.clone();
    Ok(Json(json!({ "key": key })))
}

// ---------------------------------------------------------------------------
// Workspaces
// ---------------------------------------------------------------------------

async fn list_workspaces(State(state): State<SharedState>) -> ApiResult<Vec<Workspace>> {
    let storage = state.get_storage()?;
    Ok(Json(storage.list_workspaces()?))
}

async fn create_workspace(
    State(state): State<SharedState>,
    Json(workspace): Json<Workspace>,
) -> ApiResult<Workspace> {
    if workspace.id.trim().is_empty()
        || workspace.name.trim().is_empty()
        || workspace.roots.iter().all(|root| root.trim().is_empty())
    {
        return Err(ApiError(anyhow::anyhow!(
            "workspace id, name, and at least one root path are required"
        )));
    }
    let storage = state.get_storage()?;
    storage.create_workspace(&workspace)?;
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
    let storage = state.get_storage()?;
    let all = storage.list_workspaces()?;
    Ok(Json(all.into_iter().find(|w| w.id == id)))
}

async fn delete_workspace(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_workspace(&id)?;
    Ok(Json(serde_json::json!({ "deleted": id })))
}

// ---------------------------------------------------------------------------
// Workspace API Keys (Sprint 16)
// ---------------------------------------------------------------------------

fn generate_workspace_api_key() -> String {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    let hex_str: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    format!("bws_{}", hex_str)
}

async fn create_workspace_api_key(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    // Verify workspace exists
    let exists = storage.list_workspaces()?.into_iter().any(|w| w.id == id);
    if !exists {
        return Err(ApiError(anyhow::anyhow!("workspace not found: {id}")));
    }
    let raw_key = generate_workspace_api_key();
    let hash = format!("{:x}", sha2::Sha256::digest(raw_key.as_bytes()));
    storage.set_workspace_api_key(&id, &hash)?;
    Ok(Json(serde_json::json!({
        "workspace_id": id,
        "api_key": raw_key,
        "note": "store this key — it cannot be retrieved again"
    })))
}

async fn revoke_workspace_api_key(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_workspace_api_key(&id)?;
    Ok(Json(
        serde_json::json!({ "revoked": true, "workspace_id": id }),
    ))
}

// ---------------------------------------------------------------------------
// Per-record deletion (UX-2402)
// ---------------------------------------------------------------------------

// DELETE /api/v1/workspaces/{id}/memory/episodes/{episode_id}
async fn delete_episode(
    Path((ws_id, episode_id)): Path<(String, String)>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_episode(&ws_id, &episode_id)?;
    Ok(Json(json!({"deleted": true})))
}

// DELETE /api/v1/workspaces/{id}/memory/facts/{fact_id}
async fn delete_fact(
    Path((ws_id, fact_id)): Path<(String, String)>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_fact(&ws_id, &fact_id)?;
    Ok(Json(json!({"deleted": true})))
}

// DELETE /api/v1/workspaces/{id}/conversations/{conv_id}
async fn delete_conversation(
    Path((ws_id, conv_id)): Path<(String, String)>,
    State(state): State<SharedState>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    storage.delete_conversation(&ws_id, &conv_id)?;
    Ok(Json(json!({"deleted": true})))
}

// ---------------------------------------------------------------------------
// TechStack
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct TechStackId {
    workspace_id: String,
}

/// GET /api/v1/techstack — list all stored tech stacks (global view).
async fn list_all_techstacks(State(state): State<SharedState>) -> ApiResult<Value> {
    let base_dir = &state.base_dir;
    match brainiak_techstack::load_tech_stack(base_dir)? {
        Some(stack) => Ok(Json(serde_json::to_value(&stack)?)),
        None => Ok(Json(serde_json::Value::Null)),
    }
}

/// GET /api/v1/techstack/{workspace_id} — get tech stack for a specific workspace.
async fn get_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let base_dir = &state.base_dir;
    match brainiak_techstack::load_tech_stack(base_dir)? {
        Some(stack) if stack.workspace_id == workspace_id => {
            Ok(Json(serde_json::to_value(&stack)?))
        }
        _ => Ok(Json(serde_json::Value::Null)),
    }
}

/// POST /api/v1/techstack/{workspace_id} — analyze workspace projects and persist the stack.
async fn analyze_and_store_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let projects = storage.list_projects(&workspace_id)?;
    let base_dir = state.base_dir.clone();

    if projects.is_empty() {
        return Err(anyhow::anyhow!(
            "no projects found in workspace '{}' — run discovery first",
            workspace_id
        )
        .into());
    }

    let stack = brainiak_techstack::analyze_workspace(&projects, &workspace_id)?;
    brainiak_techstack::store_tech_stack(&base_dir, &stack)?;
    Ok(Json(serde_json::to_value(&stack)?))
}

/// POST /api/v1/techstack/{workspace_id}/detect — analyze workspace projects but do NOT persist.
async fn detect_techstack(
    State(state): State<SharedState>,
    Path(TechStackId { workspace_id }): Path<TechStackId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let projects = storage.list_projects(&workspace_id)?;

    if projects.is_empty() {
        return Err(anyhow::anyhow!(
            "no projects found in workspace '{}' — run discovery first",
            workspace_id
        )
        .into());
    }

    let stack = brainiak_techstack::analyze_workspace(&projects, &workspace_id)?;
    Ok(Json(serde_json::to_value(&stack)?))
}

// ---------------------------------------------------------------------------
// Model providers
// ---------------------------------------------------------------------------

async fn list_providers(
    State(state): State<SharedState>,
) -> ApiResult<Vec<RemoteModelProviderConfig>> {
    let storage = state.get_storage()?;
    let providers: Vec<RemoteModelProviderConfig> = storage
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
    let storage = state.get_storage()?;
    storage.save_model_provider(&config_to_stored(&config))?;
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
    let storage = state.get_storage()?;
    Ok(Json(
        storage
            .get_model_provider(&id)?
            .as_ref()
            .and_then(stored_to_config),
    ))
}

async fn delete_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    if storage.get_model_provider(&id)?.is_none() {
        return Err(ApiError(anyhow::anyhow!("provider not found: {id}")));
    }
    storage.delete_model_provider(&id)?;
    Ok(Json(serde_json::json!({ "deleted": id })))
}

async fn test_provider(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let config = {
        let storage = state.get_storage()?;
        storage
            .get_model_provider(&id)?
            .as_ref()
            .and_then(stored_to_config)
            .ok_or_else(|| ApiError(anyhow::anyhow!("provider not found: {id}")))?
    };
    let client = create_client(config)?;
    let health = client.health_check().await?;
    Ok(Json(
        serde_json::json!({ "ok": health.ok, "message": health.message }),
    ))
}

async fn list_provider_models(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
) -> ApiResult<Value> {
    let config = {
        let storage = state.get_storage()?;
        storage
            .get_model_provider(&id)?
            .as_ref()
            .and_then(stored_to_config)
            .ok_or_else(|| ApiError(anyhow::anyhow!("provider not found: {id}")))?
    };
    let client = create_client(config)?;
    let models = client.list_models().await?;
    Ok(Json(serde_json::json!({ "models": models })))
}

// ---------------------------------------------------------------------------
// Model control plane discovery (Sprint 73)
// ---------------------------------------------------------------------------

#[derive(serde::Deserialize)]
struct ModelRecommendationQuery {
    #[serde(default = "default_model_role")]
    role: BrainiakRole,
    #[serde(default = "default_model_preset")]
    preset: ModelPreset,
    #[serde(default)]
    max_ram_bytes: Option<u64>,
    #[serde(default)]
    max_disk_bytes: Option<u64>,
    #[serde(default)]
    prefer_accelerator: AcceleratorPreference,
    #[serde(default)]
    local_only: bool,
}

fn default_model_role() -> BrainiakRole {
    BrainiakRole::Embedding
}

fn default_model_preset() -> ModelPreset {
    ModelPreset::BalancedLocal
}

async fn model_catalog() -> ApiResult<Value> {
    Ok(Json(serde_json::to_value(default_model_catalog())?))
}

async fn model_catalog_entry(Path(model_id): Path<String>) -> ApiResult<Value> {
    let catalog = default_model_catalog();
    let entry = catalog
        .entries
        .into_iter()
        .find(|entry| entry.descriptor.id == model_id)
        .ok_or_else(|| anyhow::anyhow!("model not found: {model_id}"))?;
    Ok(Json(serde_json::to_value(entry)?))
}

async fn installed_models(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let states = storage.list_installed_model_states()?;
    let managers = state.stack_managers.lock().await;
    let models = states
        .into_iter()
        .map(|model| {
            let runtime = managers.values().find_map(|manager| {
                manager.snapshot().roles.into_iter().find(|role| {
                    role.binding.model_id == model.model_id
                        && role.request.recipe.id == model.recipe_id
                })
            });
            let mut value = serde_json::to_value(&model).unwrap_or_else(|_| json!({}));
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "loaded".to_string(),
                    json!(runtime.as_ref().is_some_and(|role| role.runtime.loaded)),
                );
                object.insert(
                    "active".to_string(),
                    json!(runtime.as_ref().is_some_and(|role| role.runtime.loaded)),
                );
                object.insert(
                    "always_loaded".to_string(),
                    json!(runtime.as_ref().is_some_and(|role| {
                        role.binding.load_policy == LoadPolicy::AlwaysLoaded
                    })),
                );
            }
            value
        })
        .collect::<Vec<_>>();
    Ok(Json(serde_json::json!({
        "models": models,
        "count": models.len(),
    })))
}

async fn model_recommendations(Query(query): Query<ModelRecommendationQuery>) -> ApiResult<Value> {
    let profile = SystemHardwareProfiler.profile();
    let request = RecommendationRequest {
        role: query.role,
        preset: query.preset,
        max_ram_bytes: query.max_ram_bytes,
        max_disk_bytes: query.max_disk_bytes,
        prefer_accelerator: query.prefer_accelerator,
        local_only: query.local_only,
    };
    let result = recommend_models(&default_model_catalog(), &profile, &request);
    Ok(Json(serde_json::json!({
        "hardware": profile,
        "recommendation": result,
    })))
}

async fn model_benchmark_runs(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let runs = storage.list_model_benchmark_runs()?;
    Ok(Json(json!({
        "runs": runs,
        "count": runs.len(),
    })))
}

#[derive(serde::Deserialize)]
struct PromoteBenchmarkRequest {
    request_id: String,
    status: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(serde::Deserialize)]
struct RecordBenchmarkRequest {
    request_id: String,
    record: brainiak_bench::BenchmarkRecord,
    #[serde(default = "default_benchmark_status")]
    status: String,
}

fn default_benchmark_status() -> String {
    "benchmarked".to_string()
}

/// Persists a measured benchmark record through the validated bench path.
///
/// This is how live device measurements (llama.cpp, ONNX, OpenVINO) enter the
/// evidence store: the record is validated for identity completeness and its
/// status is checked against the synthetic/quality guards, so a synthetic
/// measurement can never be recorded as device-certified. Records carry the
/// full environment (model, revision, recipe, role, runtime, provider,
/// device, driver, corpus) required by the certification matrix.
async fn record_model_benchmark(
    State(state): State<SharedState>,
    Json(request): Json<RecordBenchmarkRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let storage = state.get_storage()?;
    let run_id = format!(
        "bench-{}-{}",
        request.record.environment.recipe_id,
        Uuid::new_v4().simple()
    );
    brainiak_bench::persist_record(
        &storage,
        &run_id,
        &request.record,
        request.status.clone(),
        Utc::now().to_rfc3339(),
    )
    .map_err(|error| anyhow::anyhow!(error))?;
    audit_model_event(
        &storage,
        "model.benchmark.record",
        &request.record.environment.corpus_id,
        &request.record.environment.model_id,
        &request.record.environment.recipe_id,
        &request.request_id,
    );
    Ok(Json(json!({
        "ok": true,
        "request_id": request.request_id,
        "run_id": run_id,
        "status": request.status,
        "synthetic": request.record.environment.synthetic,
    })))
}

/// Promotes (or demotes) a persisted benchmark run to an explicit status.
/// Evidence is re-validated through the bench crate: synthetic records can
/// never reach `device_certified`/`production_recommended`, and promotion is
/// exclusive per model/recipe (older runs become `superseded`). Every
/// transition is audited.
async fn promote_model_benchmark(
    State(state): State<SharedState>,
    Path(run_id): Path<String>,
    Json(request): Json<PromoteBenchmarkRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() || !request.confirm {
        return Err(anyhow::anyhow!(
            "request_id and confirm=true are required for benchmark promotion"
        )
        .into());
    }
    if !matches!(
        request.status.as_str(),
        "smoke_only"
            | "benchmarked"
            | "device_certified"
            | "production_recommended"
            | "failed"
            | "superseded"
    ) {
        return Err(anyhow::anyhow!("unknown benchmark status").into());
    }
    let storage = state.get_storage()?;
    let run = storage
        .get_model_benchmark_run(&run_id)?
        .ok_or_else(|| anyhow::anyhow!("benchmark run not found: {run_id}"))?;
    let record: brainiak_bench::BenchmarkRecord =
        serde_json::from_str(&run.metrics_json).map_err(|error| {
            anyhow::anyhow!("stored metrics are not a valid benchmark record: {error}")
        })?;
    brainiak_bench::validate_status(&record, &request.status)
        .map_err(|error| anyhow::anyhow!(error))?;
    let mut updated = run.clone();
    updated.status = request.status.clone();
    storage.upsert_model_benchmark_run(&updated)?;
    if matches!(
        request.status.as_str(),
        "device_certified" | "production_recommended"
    ) {
        let superseded = storage.supersede_other_benchmark_runs(
            &run.model_id,
            &run.recipe_id,
            &run.provider,
            &run.device,
            &run_id,
        )?;
        audit_model_event(
            &storage,
            "model.benchmark.promote",
            &run.corpus_id,
            &run.model_id,
            &run.recipe_id,
            &request.request_id,
        );
        let response = json!({
            "ok": true,
            "request_id": request.request_id,
            "run_id": run_id,
            "status": request.status,
            "superseded_runs": superseded,
        });
        return Ok(Json(response));
    }
    audit_model_event(
        &storage,
        "model.benchmark.status",
        &run.corpus_id,
        &run.model_id,
        &run.recipe_id,
        &request.request_id,
    );
    Ok(Json(json!({
        "ok": true,
        "request_id": request.request_id,
        "run_id": run_id,
        "status": request.status,
    })))
}

#[derive(Clone)]
struct LocalArtifactSource {
    root: PathBuf,
}

#[async_trait::async_trait]
impl ArtifactSource for LocalArtifactSource {
    async fn download(
        &self,
        artifact: &ArtifactFile,
    ) -> std::result::Result<Vec<u8>, InstallError> {
        let path = self.root.join(&artifact.path);
        if !path.starts_with(&self.root) {
            return Err(InstallError::InvalidRequest(
                "local artifact path escapes source directory".to_string(),
            ));
        }
        tokio::fs::read(path)
            .await
            .map_err(|error| InstallError::Source(error.to_string()))
    }
}

#[derive(serde::Deserialize)]
struct InstallModelRequest {
    recipe_id: String,
    request_id: String,
    source_dir: Option<String>,
    #[serde(default)]
    license_accepted: bool,
    #[serde(default)]
    download_consented: bool,
    #[serde(default)]
    cancel_requested: bool,
}

#[derive(serde::Deserialize)]
struct ModelActionRequest {
    recipe_id: String,
    request_id: String,
    #[serde(default)]
    workspace_id: String,
    #[serde(default = "default_stack_id")]
    stack_id: String,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    confirm_deactivation: bool,
}

fn operation_key(action: &str, model_id: &str, recipe_id: &str, request_id: &str) -> String {
    format!("{action}:{model_id}:{recipe_id}:{request_id}")
}

fn audit_model_event(
    storage: &Storage,
    event_type: &str,
    workspace_id: &str,
    model_id: &str,
    recipe_id: &str,
    request_id: &str,
) {
    let detail = format!("model={model_id} recipe={recipe_id} request_id={request_id}");
    let _ = storage.append_audit_event(&brainiak_storage::StoredAuditEvent {
        id: Uuid::new_v4().to_string(),
        event_type: event_type.to_string(),
        workspace_id: workspace_id.to_string(),
        detail,
        actor: "api".to_string(),
        decision: "allow".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
}

#[derive(serde::Deserialize, Default)]
struct StackActionRequest {
    workspace_id: String,
    #[serde(default = "default_stack_id")]
    stack_id: String,
    #[serde(default)]
    request_id: String,
    #[serde(default)]
    allow_model_download: bool,
    #[serde(default)]
    load_consent: bool,
    #[serde(default)]
    max_loaded_models: Option<usize>,
    #[serde(default)]
    max_ram_bytes: Option<u64>,
    #[serde(default)]
    max_disk_bytes: Option<u64>,
    #[serde(default)]
    max_batch_size: Option<usize>,
}

fn default_stack_id() -> String {
    "default".to_string()
}

fn stack_budget(request: &StackActionRequest) -> StackResourceBudget {
    StackResourceBudget {
        max_loaded_models: request.max_loaded_models.unwrap_or(usize::MAX),
        max_ram_bytes: request.max_ram_bytes.unwrap_or(u64::MAX),
        max_disk_bytes: request.max_disk_bytes.unwrap_or(u64::MAX),
        max_batch_size: request.max_batch_size.unwrap_or(usize::MAX),
        ..Default::default()
    }
}

fn stack_key(workspace_id: &str, stack_id: &str) -> String {
    format!("{workspace_id}\0{stack_id}")
}

fn stack_manager(
    state: &AppState,
    storage: &Storage,
    workspace_id: &str,
    stack_id: &str,
) -> anyhow::Result<ModelStackManager<ApiStackRuntime>> {
    let mut manager =
        ModelStackManager::new(ApiStackRuntime, stack_id, state.model_progress.clone())?;
    for view in storage.list_role_bindings(workspace_id)? {
        let recipe = storage
            .get_latest_model_recipe(&view.model_id)?
            .ok_or_else(|| anyhow::anyhow!("model recipe not found: {}", view.model_id))?;
        let role = view.role;
        let execution_policy = view.execution_policy;
        let allow_provider_fallback = execution_policy.allow_fallback;
        let provider_selection = execution_policy
            .preferred_provider
            .as_deref()
            .map(ProviderSelection::parse)
            .transpose()
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let binding = RoleBinding {
            role,
            model_id: view.model_id.clone(),
            enabled: view.enabled,
            required: view.required,
            load_policy: view.load_policy,
            execution_policy,
            resource_budget: view.resource_budget,
            data_flow: view.data_flow,
        };
        binding
            .validate_data_flow(&recipe)
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        manager.bind(
            binding,
            RuntimeLoadRequest {
                recipe: recipe.clone(),
                role,
                install_root: state
                    .base_dir
                    .join("models")
                    .join(&view.model_id)
                    .join(&recipe.id),
                provider_selection,
                allow_provider_fallback,
            },
        )?;
    }
    if let Some(snapshot) =
        ModelStackManager::<ApiStackRuntime>::load_state(storage, workspace_id, stack_id)?
    {
        manager.restore_snapshot(snapshot)?;
    }
    Ok(manager)
}

fn stack_report_json(report: &StackActivationReport) -> anyhow::Result<Value> {
    Ok(serde_json::to_value(report)?)
}

async fn list_model_stacks(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let workspaces = storage.list_workspaces()?;
    let mut stacks = Vec::new();
    for workspace in workspaces {
        let bindings = storage.list_role_bindings(&workspace.id)?;
        let persisted = storage.get_stack_state(&workspace.id, "default")?;
        stacks.push(json!({
            "workspace_id": workspace.id,
            "stack_id": "default",
            "bindings": bindings,
            "active": persisted.as_ref().is_some_and(|state| state.active),
            "updated_at": persisted.map(|state| state.updated_at),
        }));
    }
    Ok(Json(json!({ "stacks": stacks, "count": stacks.len() })))
}

async fn preview_model_stack(
    State(state): State<SharedState>,
    Json(request): Json<StackActionRequest>,
) -> ApiResult<Value> {
    let workspace_id = request.workspace_id.clone();
    let storage = state.get_storage()?;
    let bindings = storage.list_role_bindings(&workspace_id)?;
    let mut total_disk_bytes = 0u64;
    let mut total_ram_bytes = 0u64;
    let mut roles = Vec::new();
    for binding in bindings {
        let recipe = storage.get_latest_model_recipe(&binding.model_id)?;
        let (disk_bytes, ram_bytes, runtime) = recipe
            .map(|recipe| {
                total_disk_bytes = total_disk_bytes.saturating_add(recipe.installed.bytes);
                total_ram_bytes = total_ram_bytes.saturating_add(recipe.peak_ram.bytes);
                (
                    recipe.installed.bytes,
                    recipe.peak_ram.bytes,
                    recipe.runtime.name,
                )
            })
            .unwrap_or((0, 0, "unregistered".to_string()));
        roles.push(json!({
            "role": binding.role,
            "model_id": binding.model_id,
            "capability": binding.capability,
            "enabled": binding.enabled,
            "required": binding.required,
            "load_policy": binding.load_policy,
            "execution_policy": binding.execution_policy,
            "data_flow": binding.data_flow,
            "runtime": runtime,
            "installed_bytes": disk_bytes,
            "peak_ram_bytes": ram_bytes,
            "status": binding.status,
        }));
    }
    let manager = stack_manager(&state, &storage, &workspace_id, &request.stack_id)?;
    let budget = stack_budget(&request);
    let admission = manager.preview_admission(&budget, None);
    Ok(Json(json!({
        "workspace_id": workspace_id,
        "stack_id": request.stack_id,
        "roles": roles,
        "consent": {
            "allow_model_download": request.allow_model_download,
            "load_consent": request.load_consent,
        },
            "admission": admission,
    })))
}

async fn activate_model_stack(
    State(state): State<SharedState>,
    Json(request): Json<StackActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() || !request.load_consent {
        return Err(anyhow::anyhow!(
            "request_id and load_consent=true are required for stack activation"
        )
        .into());
    }
    let workspace_id = request.workspace_id.clone();
    let operation = operation_key(
        "stack-activate",
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    storage
        .get_workspace(&workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;
    let key = stack_key(&workspace_id, &request.stack_id);
    let mut managers = state.stack_managers.lock().await;
    if !managers.contains_key(&key) {
        managers.insert(
            key.clone(),
            stack_manager(&state, &storage, &workspace_id, &request.stack_id)?,
        );
    }
    let manager = managers
        .get_mut(&key)
        .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
    let budget = stack_budget(&request);
    let report = manager
        .activate_with_budget(&request.request_id, &budget, None)
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    manager
        .save_state(&storage, &workspace_id)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let snapshot = manager.snapshot();
    let response = json!({
        "ok": report.activated,
        "workspace_id": workspace_id,
        "stack_id": request.stack_id,
        "request_id": request.request_id,
        "active": report.activated,
        "load_consent": true,
        "report": stack_report_json(&report)?,
        "snapshot": snapshot,
    });
    audit_model_event(
        &storage,
        "model.stack.activate",
        &workspace_id,
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

async fn deactivate_model_stack(
    State(state): State<SharedState>,
    Json(request): Json<StackActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let workspace_id = request.workspace_id.clone();
    let operation = operation_key(
        "stack-deactivate",
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    storage
        .get_workspace(&workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {workspace_id}"))?;
    let key = stack_key(&workspace_id, &request.stack_id);
    let mut managers = state.stack_managers.lock().await;
    if !managers.contains_key(&key) {
        managers.insert(
            key.clone(),
            stack_manager(&state, &storage, &workspace_id, &request.stack_id)?,
        );
    }
    let manager = managers
        .get_mut(&key)
        .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
    manager
        .deactivate(&request.request_id)
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    manager
        .save_state(&storage, &workspace_id)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let response = json!({
        "ok": true,
        "workspace_id": workspace_id,
        "stack_id": request.stack_id,
        "request_id": request.request_id,
        "active": false,
        "snapshot": manager.snapshot(),
    });
    audit_model_event(
        &storage,
        "model.stack.deactivate",
        &workspace_id,
        &workspace_id,
        &request.stack_id,
        &request.request_id,
    );
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

fn catalog_entry_for_model(
    model_id: &str,
) -> anyhow::Result<(brainiak_models::ModelDescriptor, ModelRecipe)> {
    default_model_catalog()
        .entries
        .into_iter()
        .find_map(|entry| {
            if entry.descriptor.id != model_id {
                return None;
            }
            entry
                .recipes
                .into_iter()
                .next()
                .map(|recipe| (entry.descriptor, recipe))
        })
        .ok_or_else(|| anyhow::anyhow!("model not found in catalog: {model_id}"))
}

fn recipe_for_model(
    storage: &Storage,
    model_id: &str,
    recipe_id: &str,
) -> anyhow::Result<(brainiak_models::ModelDescriptor, ModelRecipe)> {
    let descriptor = storage
        .get_model_descriptor(model_id)?
        .or_else(|| {
            catalog_entry_for_model(model_id)
                .ok()
                .map(|(descriptor, _)| descriptor)
        })
        .ok_or_else(|| anyhow::anyhow!("model not found: {model_id}"))?;
    let recipe = storage
        .get_model_recipe(recipe_id)?
        .or_else(|| {
            default_model_catalog()
                .entries
                .into_iter()
                .find(|entry| entry.descriptor.id == model_id)
                .and_then(|entry| {
                    entry
                        .recipes
                        .into_iter()
                        .find(|recipe| recipe.id == recipe_id)
                })
        })
        .ok_or_else(|| anyhow::anyhow!("recipe not found: {recipe_id}"))?;
    if recipe.model_id != model_id {
        return Err(anyhow::anyhow!("recipe does not belong to model"));
    }
    Ok((descriptor, recipe))
}

#[derive(serde::Deserialize)]
struct RegisterArtifactRequest {
    request_id: String,
    /// Computed SHA-256 of the local artifact bytes (from the provisioning
    /// manifest or any user-run hash tool). Must match the downloaded file.
    sha256: String,
    size_bytes: u64,
    #[serde(default)]
    license_accepted: bool,
}

/// Registers real, locally computed artifact metadata for a catalog recipe.
///
/// The embedded catalog ships fixture (zero) hashes because real hashes only
/// exist after an operator downloads the model. This endpoint lets that
/// operator record the hashes they verified locally, replacing the fixture
/// row for exactly one recipe. The values are validated for shape (64 hex
/// chars, non-zero size) and the recipe must already exist in the catalog or
/// storage. Every registration is audited.
async fn register_model_artifact(
    State(state): State<SharedState>,
    Path((model_id, recipe_id)): Path<(String, String)>,
    Json(request): Json<RegisterArtifactRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    if !request.license_accepted {
        return Err(
            anyhow::anyhow!("license_accepted=true is required to register artifacts").into(),
        );
    }
    let sha = request.sha256.trim().to_lowercase();
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(anyhow::anyhow!("sha256 must be 64 hex characters").into());
    }
    if request.size_bytes == 0 {
        return Err(anyhow::anyhow!("size_bytes must be greater than zero").into());
    }
    let storage = state.get_storage()?;
    let (descriptor, mut recipe) = recipe_for_model(&storage, &model_id, &recipe_id)?;
    for artifact in &mut recipe.artifacts {
        artifact.sha256 = sha.clone();
        artifact.size_bytes = request.size_bytes;
    }
    if recipe.artifacts.is_empty() {
        return Err(anyhow::anyhow!("recipe has no local artifacts to register").into());
    }
    recipe
        .validate(&descriptor)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    // save_model_recipe validates against the stored descriptor and upserts
    // the artifact rows with the real hashes.
    storage.save_model_recipe(&recipe)?;
    audit_model_event(
        &storage,
        "model.artifact.register",
        "global",
        &model_id,
        &recipe_id,
        &request.request_id,
    );
    Ok(Json(json!({
        "ok": true,
        "request_id": request.request_id,
        "model_id": model_id,
        "recipe_id": recipe_id,
        "sha256": sha,
        "size_bytes": request.size_bytes,
        "registered": recipe.artifacts.len(),
    })))
}

async fn install_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Json(request): Json<InstallModelRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let operation = operation_key(
        "install",
        &model_id,
        &request.recipe_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    state.model_progress.publish(
        ModelProgressKind::InstallStarted,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "install_started".to_string(),
            ..Default::default()
        },
    );
    let (descriptor, recipe, destination, source_dir) = {
        let storage = state.get_storage()?;
        let (descriptor, recipe) = recipe_for_model(&storage, &model_id, &request.recipe_id)?;
        if recipe.format == ModelFormat::RemoteOpenAiCompatible {
            return Err(
                anyhow::anyhow!("remote recipes do not have local install artifacts").into(),
            );
        }
        storage.save_model_descriptor(&descriptor)?;
        storage.save_model_recipe(&recipe)?;
        let source_dir = request
            .source_dir
            .clone()
            .ok_or_else(|| anyhow::anyhow!("source_dir is required; downloads are not implicit"))?;
        let destination = state
            .base_dir
            .join("models")
            .join(&model_id)
            .join(&request.recipe_id);
        (descriptor, recipe, destination, PathBuf::from(source_dir))
    };
    let installer = ModelInstaller::new(LocalArtifactSource { root: source_dir });
    let installed = match installer
        .install(&InstallRequest {
            model_id: model_id.clone(),
            recipe: recipe.clone(),
            destination: destination.clone(),
            license_accepted: request.license_accepted,
            download_consented: request.download_consented,
            request_id: request.request_id.clone(),
            cancel_requested: request.cancel_requested,
        })
        .await
    {
        Ok(installed) => installed,
        Err(error) => {
            state.model_progress.publish(
                ModelProgressKind::InstallFailed,
                &request.request_id,
                ProgressDetails {
                    model_id: Some(model_id.clone()),
                    recipe_id: Some(request.recipe_id.clone()),
                    status: "install_failed".to_string(),
                    error_code: Some("install_failed".to_string()),
                    ..Default::default()
                },
            );
            return Err(anyhow::anyhow!(error.to_string()).into());
        }
    };
    let installed_state = InstalledModelState {
        model_id: model_id.clone(),
        recipe_id: recipe.id.clone(),
        revision: recipe.revision.clone(),
        install_path: Some(destination.to_string_lossy().into_owned()),
        downloaded: true,
        verified: true,
        installed: true,
        enabled: false,
        failed: false,
        failure_code: None,
        failure_detail: None,
        accepted_license: Some(descriptor.license),
        updated_at: Utc::now().to_rfc3339(),
    };
    let storage = state.get_storage()?;
    storage.set_installed_model_state(&installed_state)?;
    let artifacts = installed
        .into_iter()
        .map(|artifact| {
            json!({
                "path": artifact.path,
                "bytes": artifact.bytes,
                "sha256": artifact.sha256,
            })
        })
        .collect::<Vec<_>>();
    let total_bytes = artifacts
        .iter()
        .filter_map(|artifact| artifact["bytes"].as_u64())
        .sum();
    state.model_progress.publish(
        ModelProgressKind::InstallProgress,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "install_copied".to_string(),
            bytes_completed: Some(total_bytes),
            bytes_total: Some(total_bytes),
            percentage: Some(100),
            ..Default::default()
        },
    );
    state.model_progress.publish(
        ModelProgressKind::InstallVerified,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "install_verified".to_string(),
            ..Default::default()
        },
    );
    let response = json!({
        "ok": true,
        "request_id": request.request_id,
        "state": installed_state,
        "artifacts": artifacts,
        "loaded": false,
        "active": false,
    });
    {
        let audit = state.get_storage()?;
        audit_model_event(
            &audit,
            "model.install",
            "global",
            &model_id,
            &request.recipe_id,
            &request.request_id,
        );
    }
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

async fn update_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Json(request): Json<InstallModelRequest>,
) -> ApiResult<Value> {
    install_model(State(state), Path(model_id), Json(request)).await
}

async fn update_model_enabled(
    State(state): State<SharedState>,
    Path((model_id, enabled)): Path<(String, bool)>,
    Json(request): Json<ModelActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let operation = operation_key(
        if enabled { "enable" } else { "disable" },
        &model_id,
        &request.recipe_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    let mut state_row = storage
        .get_installed_model_state(&model_id, &request.recipe_id)?
        .ok_or_else(|| anyhow::anyhow!("installed model state not found"))?;
    if enabled && !state_row.installed {
        return Err(anyhow::anyhow!("model must be installed before enabling").into());
    }
    state_row.enabled = enabled;
    state_row.updated_at = Utc::now().to_rfc3339();
    storage.set_installed_model_state(&state_row)?;
    let response = json!({
        "ok": true,
        "request_id": request.request_id,
        "state": state_row,
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

async fn load_or_unload_model(
    State(state): State<SharedState>,
    Path((model_id, action)): Path<(String, String)>,
    Json(request): Json<ModelActionRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() || request.workspace_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    if action != "load" && action != "unload" {
        return Err(anyhow::anyhow!("runtime action must be load or unload").into());
    }
    let operation = operation_key(&action, &model_id, &request.recipe_id, &request.request_id);
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    let installed = storage
        .get_installed_model_state(&model_id, &request.recipe_id)?
        .ok_or_else(|| anyhow::anyhow!("installed model state not found"))?;
    if !installed.installed || !installed.enabled {
        return Err(anyhow::anyhow!(
            "model must be installed and enabled before runtime activation"
        )
        .into());
    }
    storage
        .get_workspace(&request.workspace_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {}", request.workspace_id))?;
    let key = stack_key(&request.workspace_id, &request.stack_id);
    let mut managers = state.stack_managers.lock().await;
    if !managers.contains_key(&key) {
        managers.insert(
            key.clone(),
            stack_manager(&state, &storage, &request.workspace_id, &request.stack_id)?,
        );
    }
    let manager = managers
        .get_mut(&key)
        .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
    let roles = manager
        .snapshot()
        .roles
        .into_iter()
        .filter(|role| {
            role.binding.model_id == model_id && role.request.recipe.id == request.recipe_id
        })
        .map(|role| role.binding.role)
        .collect::<Vec<_>>();
    if roles.is_empty() {
        return Err(anyhow::anyhow!("model is not bound to the requested workspace stack").into());
    }
    for role in roles {
        if action == "load" {
            manager
                .load_role_with_budget(
                    role,
                    &request.request_id,
                    &StackResourceBudget::default(),
                    None,
                )
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        } else {
            manager
                .unload_role(role, &request.request_id)
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
    }
    manager
        .save_state(&storage, &request.workspace_id)
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let states = manager.states();
    let loaded = states
        .iter()
        .filter(|state| state.model_id == model_id)
        .any(|state| state.loaded);
    let response = json!({
        "ok": true,
        "request_id": request.request_id,
        "workspace_id": request.workspace_id,
        "stack_id": request.stack_id,
        "model_id": model_id,
        "recipe_id": request.recipe_id,
        "loaded": loaded,
        "active": manager.is_active(),
        "runtime_states": states,
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

#[derive(serde::Deserialize)]
struct BenchmarkModelRequest {
    recipe_id: String,
    request_id: String,
    #[serde(default)]
    workspace_id: String,
}

async fn benchmark_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Json(request): Json<BenchmarkModelRequest>,
) -> ApiResult<Value> {
    if request.request_id.trim().is_empty() {
        return Err(anyhow::anyhow!("request_id is required").into());
    }
    let operation = operation_key(
        "benchmark",
        &model_id,
        &request.recipe_id,
        &request.request_id,
    );
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    let installed = storage
        .get_installed_model_state(&model_id, &request.recipe_id)?
        .ok_or_else(|| anyhow::anyhow!("installed model state not found"))?;
    if !installed.installed || !installed.verified {
        return Err(
            anyhow::anyhow!("model must be installed and verified before benchmarking").into(),
        );
    }
    state.model_progress.publish(
        ModelProgressKind::BenchmarkFailed,
        &request.request_id,
        ProgressDetails {
            model_id: Some(model_id.clone()),
            recipe_id: Some(request.recipe_id.clone()),
            status: "benchmark_unavailable".to_string(),
            error_code: Some("runtime_unavailable".to_string()),
            ..Default::default()
        },
    );
    let response = json!({
        "ok": false,
        "request_id": request.request_id,
        "workspace_id": request.workspace_id,
        "model_id": model_id,
        "recipe_id": request.recipe_id,
        "status": "unavailable",
        "failure_code": "runtime_unavailable",
        "detail": "benchmark runtime is not provisioned in this API build",
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

async fn model_progress(
    State(state): State<SharedState>,
    Path(request_id): Path<String>,
) -> ApiResult<Value> {
    Ok(Json(json!({
        "request_id": request_id,
        "event": state.model_progress.latest(&request_id),
    })))
}

/// Reports what runtimes are actually installed on this machine, plus manual
/// guides for anything the user may want to enable.
///
/// Read-only and consent-driven: `GET` returns what works now (plus guides
/// for what is missing); `POST` returns the manual installation guide for one
/// accelerator the user chose. Brainiak never executes these steps.
async fn runtime_discovery() -> Json<Value> {
    let discovery = brainiak_local_models::discovery::discover_environment();
    Json(serde_json::to_value(&discovery).unwrap_or_else(|_| json!({})))
}

/// Returns the manual installation guide for one accelerator the user opted
/// into. Brainiak shows the steps; the user executes them outside Brainiak.
#[derive(serde::Deserialize)]
struct RuntimeGuideQuery {
    accelerator: String,
}

/// Returns the manual installation guide for one accelerator the user opted
/// into. Brainiak shows the steps; the user executes them outside Brainiak.
async fn runtime_provisioning_guide(Query(query): Query<RuntimeGuideQuery>) -> ApiResult<Value> {
    let guide = brainiak_local_models::discovery::provisioning_guide(&query.accelerator);
    Ok(Json(serde_json::to_value(guide)?))
}

async fn delete_model(
    State(state): State<SharedState>,
    Path(model_id): Path<String>,
    Query(query): Query<ModelActionRequest>,
) -> ApiResult<Value> {
    if query.request_id.trim().is_empty() || !query.confirm {
        return Err(
            anyhow::anyhow!("request_id and confirm=true are required for model removal").into(),
        );
    }
    let operation = operation_key("delete", &model_id, &query.recipe_id, &query.request_id);
    let mut operations = state.model_operations.lock().await;
    if let Some(response) = operations.get(&operation).cloned() {
        return Ok(Json(response));
    }
    let storage = state.get_storage()?;
    if !query.workspace_id.trim().is_empty() {
        let key = stack_key(&query.workspace_id, &query.stack_id);
        let mut managers = state.stack_managers.lock().await;
        if !managers.contains_key(&key) {
            managers.insert(
                key.clone(),
                stack_manager(&state, &storage, &query.workspace_id, &query.stack_id)?,
            );
        }
        let manager = managers
            .get_mut(&key)
            .ok_or_else(|| anyhow::anyhow!("stack manager was not initialized"))?;
        let model_is_active = manager.is_active()
            || storage
                .get_stack_state(&query.workspace_id, &query.stack_id)?
                .is_some_and(|state| state.active);
        let model_is_bound = manager.snapshot().roles.iter().any(|role| {
            role.binding.model_id == model_id && role.request.recipe.id == query.recipe_id
        });
        if model_is_active && model_is_bound && !query.confirm_deactivation {
            return Err(anyhow::anyhow!(
                "model is in an active stack; set confirm_deactivation=true before removal"
            )
            .into());
        }
        if model_is_active && model_is_bound {
            manager
                .deactivate(&query.request_id)
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            manager
                .save_state(&storage, &query.workspace_id)
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
    }
    let deleted = storage.delete_installed_model_state(&model_id, &query.recipe_id)?;
    if !deleted {
        return Err(anyhow::anyhow!("installed model state not found").into());
    }
    let path = state
        .base_dir
        .join("models")
        .join(&model_id)
        .join(&query.recipe_id);
    let _ = tokio::fs::remove_dir_all(path).await;
    audit_model_event(
        &storage,
        "model.delete",
        &query.workspace_id,
        &model_id,
        &query.recipe_id,
        &query.request_id,
    );
    let response = json!({
        "ok": true,
        "request_id": query.request_id,
        "deleted": true,
        "model_id": model_id,
        "recipe_id": query.recipe_id,
    });
    operations.insert(operation, response.clone());
    Ok(Json(response))
}

// ---------------------------------------------------------------------------
// Subagents
// ---------------------------------------------------------------------------

async fn list_subagents(
    State(state): State<SharedState>,
) -> ApiResult<Vec<brainiak_subagents::SubagentProfile>> {
    let storage = state.get_storage()?;
    let stored = storage.list_all_subagent_profiles()?;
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
    let storage = state.get_storage()?;
    let profile = brainiak_subagents::generate_profile(
        &req.profile,
        &req.provider,
        &req.workspace,
        brainiak_subagents::ModelStrategy::PreferFreeOrIncluded,
    );
    let now = Utc::now().to_rfc3339();
    let profile_json = serde_json::to_string(&profile)?;
    storage.save_subagent_profile(&brainiak_storage::StoredSubagentProfile {
        id: profile.id.clone(),
        provider_kind: req.provider.clone(),
        workspace_id: req.workspace.clone(),
        profile_json,
        created_at: now.clone(),
        updated_at: now,
    })?;

    if req.install {
        let ws_roots = storage.list_workspaces()?;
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
    let (index, tool_req) = {
        let index = brainiak_mcp::cache::get_or_load_index(
            &state.base_dir.to_string_lossy(),
            &req.workspace_id,
        )
        .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));
        let tool_req = brainiak_core::ToolRequest {
            workspace_id: req.workspace_id.clone(),
            project_id: None,
            tool: "prepare_context_pack".to_string(),
            args: json!({
                "task": req.task,
                "memory_path": state.base_dir.join("workspaces").join(&req.workspace_id).join("memory.json").to_string_lossy(),
                "db_path": state.base_dir.join("auth.db").to_string_lossy()
            }),
            request_id: Uuid::new_v4().to_string(),
        };
        (index, tool_req)
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, index)
        .await
        .map_err(|e| anyhow::anyhow!("spawn_blocking join error: {e}"))?;
    Ok(Json(resp.data))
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
    let key_path = state.base_dir.join("secrets").join("backup.key");
    let key = brainiak_backup::load_or_create_backup_key(&key_path)?;
    let nonce = brainiak_backup::generate_nonce();
    let ws_memory = state
        .base_dir
        .join("workspaces")
        .join(&req.workspace_id)
        .join("memory.json");
    let payload = std::fs::read(ws_memory).unwrap_or_else(|_| b"{}".to_vec());
    let (manifest, encrypted) =
        brainiak_backup::create_backup_payload(&req.workspace_id, &payload, &key, &nonce)?;
    let blob = brainiak_backup::export_encrypted_base64(&encrypted);
    let backup_dir = state.base_dir.join("backups");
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
    event_type: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
}

async fn list_audit_events(
    State(state): State<SharedState>,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let events = storage.search_audit_events(
        q.workspace_id.as_deref().filter(|w| !w.is_empty()),
        q.event_type.as_deref(),
        q.date_from.as_deref(),
        q.date_to.as_deref(),
        500,
    )?;
    let count = events.len();
    Ok(Json(
        serde_json::json!({ "events": events, "count": count }),
    ))
}

#[derive(Deserialize)]
struct AuditExportQuery {
    workspace_id: Option<String>,
    event_type: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    #[serde(default)]
    format: String,
}

async fn export_audit_csv(
    State(state): State<SharedState>,
    Query(q): Query<AuditExportQuery>,
) -> Result<Response, ApiError> {
    if q.format != "csv" {
        return Err(ApiError(anyhow::anyhow!(
            "unsupported format: {}",
            q.format
        )));
    }
    let storage = state.get_storage()?;
    let csv = storage.export_audit_csv(
        q.workspace_id.as_deref().filter(|w| !w.is_empty()),
        q.event_type.as_deref(),
        q.date_from.as_deref(),
        q.date_to.as_deref(),
    )?;
    // SEC: sanitize filename parts — user-controlled date params could contain
    // CR/LF, which makes Response::builder().unwrap() panic the handler.
    let safe = |s: &str| {
        let cleaned: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if cleaned.is_empty() {
            "all".to_string()
        } else {
            cleaned
        }
    };
    let filename = format!(
        "audit-{}-{}.csv",
        safe(q.date_from.as_deref().unwrap_or("all")),
        safe(q.date_to.as_deref().unwrap_or("all")),
    );
    Response::builder()
        .header("content-type", "text/csv; charset=utf-8")
        .header(
            "content-disposition",
            format!("attachment; filename=\"{filename}\""),
        )
        .body(Body::from(csv))
        .map_err(|e| ApiError(anyhow::anyhow!("failed to build response: {e}")))
}

// ---------------------------------------------------------------------------
// Projects API (Phase 8)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ProjectQuery {
    workspace: Option<String>,
}

async fn list_projects_api(
    State(state): State<SharedState>,
    Query(q): Query<ProjectQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = q.workspace.as_deref().unwrap_or("");

    let projects = storage.list_projects(ws_id)?;
    Ok(Json(
        serde_json::json!({ "projects": projects, "count": projects.len() }),
    ))
}

/// Discover candidate projects (subdirectories with project markers) WITHOUT
/// registering them. The frontend shows a modal so the user can pick which
/// ones to promote to real projects.
async fn discover_candidates_api(
    State(state): State<SharedState>,
    Query(q): Query<ProjectQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = q.workspace.as_deref().unwrap_or("");

    if ws_id.is_empty() {
        return Ok(Json(serde_json::json!({ "candidates": [], "count": 0 })));
    }

    let ws = storage
        .get_workspace(ws_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {ws_id}"))?;

    // Get all candidates (not yet registered)
    let all_candidates = storage.discover_candidates(&ws);

    // Filter out already-registered projects by project_id
    let existing_ids: std::collections::HashSet<String> = storage
        .list_projects(ws_id)?
        .into_iter()
        .map(|p| p.id)
        .collect();

    let new_candidates: Vec<&brainiak_core::Project> = all_candidates
        .iter()
        .filter(|c| !existing_ids.contains(&c.id))
        .collect();

    let count = new_candidates.len();
    Ok(Json(
        serde_json::json!({ "candidates": new_candidates, "count": count }),
    ))
}

/// Confirm (register) one or more candidate projects. The frontend sends the
/// list of project IDs the user selected.
#[derive(Deserialize)]
struct ConfirmProjectsBody {
    workspace: Option<String>,
    /// Project IDs to register (e.g. "Personal/Brainiak_Memory_System")
    project_ids: Vec<String>,
}

async fn confirm_projects_api(
    State(state): State<SharedState>,
    Json(body): Json<ConfirmProjectsBody>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = body.workspace.as_deref().unwrap_or("");

    if ws_id.is_empty() {
        return Err(anyhow::anyhow!("workspace is required").into());
    }

    let ws = storage
        .get_workspace(ws_id)?
        .ok_or_else(|| anyhow::anyhow!("workspace not found: {ws_id}"))?;

    let candidates = storage.discover_candidates(&ws);
    let mut registered = 0usize;

    for pid in &body.project_ids {
        if let Some(project) = candidates.iter().find(|c| &c.id == pid) {
            storage.create_project(project)?;
            registered += 1;
        }
    }

    Ok(Json(serde_json::json!({ "registered": registered })))
}

// ---------------------------------------------------------------------------
// Conversations API (Phase 8)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ConversationQuery {
    workspace: Option<String>,
}

async fn list_conversations_api(
    State(state): State<SharedState>,
    Query(q): Query<ConversationQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws = q.workspace.as_deref().unwrap_or("");
    let conversations = storage.list_conversations(ws)?;
    Ok(Json(
        serde_json::json!({ "conversations": conversations, "count": conversations.len() }),
    ))
}

#[derive(Deserialize)]
struct ConversationSearchQuery {
    workspace: String,
    query: String,
    #[serde(default = "default_limit")]
    limit: u32,
}

fn default_limit() -> u32 {
    10
}

async fn search_conversations_api(
    State(state): State<SharedState>,
    Query(q): Query<ConversationSearchQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let results = storage.search_conversation_messages(&q.workspace, &q.query, q.limit)?;
    Ok(Json(
        serde_json::json!({ "results": results, "count": results.len() }),
    ))
}

// ----- Conversation Import (Bloco D) -----

#[derive(Deserialize)]
struct ImportQuery {
    workspace: String,
    project_id: Option<String>,
}

/// POST /api/v1/conversations/import
/// Detects & imports all chat history sources for the given workspace.
async fn import_conversations_api(
    State(state): State<SharedState>,
    Query(q): Query<ImportQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let results = brainiak_conversations::import_all_sources(
        &storage,
        &q.workspace,
        q.project_id.as_deref(),
    )?;
    let total: u32 = results.iter().map(|r| r.messages_imported).sum();
    Ok(Json(serde_json::json!({
        "imported": true,
        "sources": results.len(),
        "total_messages": total,
        "results": results,
    })))
}

/// GET /api/v1/conversations/sources
/// Lists detected chat sources (VS Code, Copilot, etc.) without importing.
async fn list_conversation_sources_api(State(_state): State<SharedState>) -> ApiResult<Value> {
    let sources = brainiak_conversations::detect_sources();
    Ok(Json(serde_json::json!({
        "sources": sources,
        "count": sources.len(),
    })))
}

/// POST /api/v1/conversations/sync-vscode
/// Import VS Code Copilot chatSessions JSONL files into Brainiak storage.
async fn sync_vscode_chats_api(
    State(state): State<SharedState>,
    Query(q): Query<ImportQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let results = brainiak_conversations::import_vscode_chat_sessions(
        &storage,
        &q.workspace,
        q.project_id.as_deref(),
    )?;
    let total: u32 = results.iter().map(|r| r.messages_imported).sum();
    Ok(Json(serde_json::json!({
        "synced": true,
        "sessions": results.len(),
        "total_messages": total,
        "results": results,
    })))
}

/// GET /api/v1/conversations/{conversation_id}/messages
/// List messages for a specific conversation.
#[derive(Deserialize)]
struct MessagesQuery {
    #[serde(default = "default_messages_limit")]
    limit: u32,
}
fn default_messages_limit() -> u32 {
    500
}

async fn list_conversation_messages_api(
    State(state): State<SharedState>,
    Path(conversation_id): Path<String>,
    Query(q): Query<MessagesQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let messages = storage.list_conversation_messages(&conversation_id, q.limit)?;
    Ok(Json(
        serde_json::json!({ "messages": messages, "count": messages.len() }),
    ))
}

// ---------------------------------------------------------------------------
// Skills API (Phase 8)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct SkillQuery {
    status: Option<String>,
}

async fn list_skills_api(
    State(state): State<SharedState>,
    Path(workspace_id): Path<String>,
    Query(q): Query<SkillQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let skills = storage.list_workflow_skills(&workspace_id, q.status.as_deref())?;
    Ok(Json(
        serde_json::json!({ "skills": skills, "count": skills.len() }),
    ))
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
    let db_path = state
        .base_dir
        .join("auth.db")
        .to_string_lossy()
        .into_owned();
    let query = q.q.as_deref().unwrap_or("");
    let episodes = search_workspace_memory_db(&db_path, &workspace_id, query, q.limit)?;
    Ok(Json(
        json!({ "episodes": episodes, "count": episodes.len() }),
    ))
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
    let db_path = state
        .base_dir
        .join("auth.db")
        .to_string_lossy()
        .into_owned();
    let id = record_event_db(
        &db_path,
        &workspace_id,
        None,
        &req.event_type,
        "api",
        json!({"content": req.content}),
        &req.sensitivity,
    )?;
    Ok(Json(
        json!({ "event_id": id, "workspace_id": workspace_id }),
    ))
}

// ---------------------------------------------------------------------------
// Event Memory (Phase 6) — dedicated list endpoint
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct EventMemoryListQuery {
    #[serde(default)]
    event_type: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default = "default_event_memory_limit")]
    limit: u32,
}

fn default_event_memory_limit() -> u32 {
    200
}

async fn list_event_memory_api(
    State(state): State<SharedState>,
    Path(MemoryWorkspaceId { workspace_id }): Path<MemoryWorkspaceId>,
    Query(q): Query<EventMemoryListQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let events = storage.search_event_memory(
        &workspace_id,
        q.query.as_deref(),
        q.project_id.as_deref(),
        q.event_type.as_deref(),
        q.limit,
    )?;
    Ok(Json(
        serde_json::json!({ "events": events, "count": events.len() }),
    ))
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
    let storage = state.get_storage()?;
    storage.set_embedding_provider_id(&req.provider_id)?;
    storage.set_embedding_model(&req.model)?;
    Ok(Json(serde_json::json!({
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
        let storage = state.get_storage()?;
        let db_path = state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned();
        let provider_id = storage.get_embedding_provider_id()?.ok_or_else(|| {
            ApiError(anyhow::anyhow!(
                "no embedding provider configured — POST /api/v1/embedding/configure first"
            ))
        })?;
        let embedding_model = storage
            .get_embedding_model()?
            .unwrap_or_else(|| "nomic-embed-text".to_string());
        let config = storage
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
    let unembedded: Vec<_> = all_episodes.into_iter().map(|se| se.episode).collect();

    if unembedded.is_empty() {
        return Ok(Json(
            serde_json::json!({ "embedded": 0, "workspace_id": workspace_id }),
        ));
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

    Ok(Json(
        json!({ "embedded": embedded, "workspace_id": workspace_id }),
    ))
}

// ---------------------------------------------------------------------------
// Graph
// ---------------------------------------------------------------------------

async fn get_graph(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    // Serve the cached payload when present — serializing 10k+ nodes/edges is
    // the dominant cost of this endpoint, and the cache is invalidated by
    // `invalidate_graph_cache` whenever the graph tables change.
    if let Some(cached) = state
        .graph_cache
        .lock()
        .ok()
        .and_then(|cache| cache.get(&id).cloned())
    {
        return Ok(Json(cached.body));
    }

    let storage = state.get_storage()?;
    let nodes = storage.query_graph_nodes(&id, None)?;
    let edges = storage.query_graph_edges(&id, None)?;

    // O(N + E) edge-count via a hash map — the previous `edges.iter().filter`
    // inside the node loop was O(N × E) (~1.5 billion comparisons at 42k
    // nodes / 35k edges), which alone made this endpoint take minutes.
    let mut degree: HashMap<&str, usize> = HashMap::with_capacity(nodes.len());
    for edge in &edges {
        *degree.entry(edge.source_id.as_str()).or_insert(0) += 1;
    }

    let nodes_json: Vec<Value> = nodes
        .iter()
        .map(|n| {
            json!({
                "id": n.id,
                "label": n.label,
                "kind": n.kind,
                "path": n.path,
                "edge_count": degree.get(n.id.as_str()).copied().unwrap_or(0),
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
    let body = serde_json::json!({
        "workspace_id": id,
        "nodes": nodes_json,
        "edges": edges_json,
    });

    if let Ok(mut cache) = state.graph_cache.lock() {
        let generation = cache.get(&id).map(|c| c.generation).unwrap_or(0) + 1;
        cache.insert(
            id.clone(),
            CachedGraph {
                generation,
                body: body.clone(),
            },
        );
    }

    Ok(Json(body))
}

/// Drop the cached graph payload for a workspace (or all of them when `id` is
/// `None`). Called after graph rebuilds so the dashboard never serves a stale
/// graph.
pub fn invalidate_graph_cache(state: &SharedState, id: Option<&str>) {
    if let Ok(mut cache) = state.graph_cache.lock() {
        match id {
            Some(id) => {
                cache.remove(id);
            }
            None => cache.clear(),
        }
    }
}

// ---------------------------------------------------------------------------
// Workspace orientation
// ---------------------------------------------------------------------------

async fn get_orientation(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let index = brainiak_mcp::cache::get_or_load_index(&state.base_dir.to_string_lossy(), &id)
        .unwrap_or_else(|_| Arc::new(brainiak_indexer::IndexOutput::default()));
    let tool_req = brainiak_core::ToolRequest {
        workspace_id: id.clone(),
        project_id: None,
        tool: "get_workspace_orientation".to_string(),
        args: json!({}),
        request_id: Uuid::new_v4().to_string(),
    };
    let resp = brainiak_mcp::handle_tool(&tool_req, index).await?;
    Ok(Json(resp.data))
}

// ---------------------------------------------------------------------------
// Workspace index search
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct IndexSearchQuery {
    workspace: String,
    q: String,
    #[serde(default = "default_index_search_limit")]
    limit: usize,
}

fn default_index_search_limit() -> usize {
    20
}

fn load_workspace_index(
    state: &SharedState,
    workspace_id: &str,
) -> Result<brainiak_indexer::IndexOutput> {
    brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), workspace_id)
        .map(|manager| (*manager.snapshot().index).clone())
        .map_err(|error| anyhow::anyhow!(error.to_string()))
}

async fn search_workspace_symbols(
    State(state): State<SharedState>,
    Query(q): Query<IndexSearchQuery>,
) -> ApiResult<Value> {
    let index = load_workspace_index(&state, &q.workspace)?;
    let matches: Vec<Value> = brainiak_indexer::find_symbol(&index, &q.q)
        .into_iter()
        .take(q.limit)
        .map(|symbol| {
            json!({
                "kind": "symbol",
                "name": symbol.name,
                "file": symbol.file,
                "line": symbol.line,
                "symbol_kind": symbol.kind,
                "exported": symbol.exported,
            })
        })
        .collect();
    Ok(Json(json!({ "matches": matches, "count": matches.len() })))
}

async fn search_workspace_files(
    State(state): State<SharedState>,
    Query(q): Query<IndexSearchQuery>,
) -> ApiResult<Value> {
    let index = load_workspace_index(&state, &q.workspace)?;
    let files: Vec<String> = brainiak_indexer::find_files_by_intent(&index, &q.q, q.limit)
        .into_iter()
        .map(|file| file.path)
        .collect();
    Ok(Json(json!({ "files": files, "count": files.len() })))
}

// ---------------------------------------------------------------------------
// Backup list / restore
// ---------------------------------------------------------------------------

async fn list_backups(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let backup_dir = state.base_dir.join("backups");
    let mut backups: Vec<Value> = vec![];
    if backup_dir.exists()
        && let Ok(entries) = std::fs::read_dir(&backup_dir)
    {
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
    Ok(Json(serde_json::json!({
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
    let backup_dir = state.base_dir.join("backups");
    let backup_file = if let Some(ref backup_id) = req.backup_id {
        // SEC: backup_id is interpolated into a filesystem path — reject anything
        // that is not a plain UUID (blocks traversal like "..\..\secrets\x").
        let is_uuid = uuid::Uuid::parse_str(backup_id).is_ok();
        if !is_uuid {
            return Err(ApiError(anyhow::anyhow!(
                "invalid backup_id: expected UUID"
            )));
        }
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
    let manifest: brainiak_backup::BackupManifest = serde_json::from_value(val["manifest"].clone())
        .map_err(|e| ApiError(anyhow::anyhow!("invalid backup manifest: {e}")))?;
    let key_path = state.base_dir.join("secrets").join("backup.key");
    let key = brainiak_backup::load_or_create_backup_key(&key_path)?;
    let encrypted = brainiak_backup::import_encrypted_base64(payload_b64)?;
    let restored = brainiak_backup::restore_with_manifest(&manifest, &encrypted, &key)?;
    let ws_memory_dir = state.base_dir.join("workspaces").join(&id);
    std::fs::create_dir_all(&ws_memory_dir)?;
    std::fs::write(ws_memory_dir.join("memory.json"), &restored)?;
    Ok(Json(serde_json::json!({
        "restored": true,
        "workspace_id": id,
        "backup_id": manifest.id,
        "bytes": restored.len(),
    })))
}

// ---------------------------------------------------------------------------
// Ops — Populate Global Knowledge from project tech stacks
// ---------------------------------------------------------------------------

/// Analyze all projects in the workspace, extract tech stack information,
/// and populate the global knowledge base (`memory_facts` with `workspace_id="global"`).
/// This makes project documentation discoverable via `search_global_knowledge`.
async fn ops_populate_global_knowledge(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let projects = storage.list_projects(&id)?;
    let db_path = state
        .base_dir
        .join("auth.db")
        .to_string_lossy()
        .into_owned();
    let base_dir = state.base_dir.clone();

    if projects.is_empty() {
        return Err(anyhow::anyhow!(
            "no projects found in workspace '{}'. Run POST /api/v1/projects/discover first.",
            id
        )
        .into());
    }

    // 1. Run tech stack analysis
    let tech_stack = brainiak_techstack::analyze_workspace(&projects, &id)?;

    // 2. Store tech stack JSON for later reference
    brainiak_techstack::store_tech_stack(&base_dir, &tech_stack)?;

    // 3. Shared HTTP client for external API enrichment
    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("brainiak-memory-system/0.1 (knowledge-enricher)")
        .build()
        .unwrap_or_default();

    let db_path_str = db_path;
    let mut facts_inserted = 0usize;

    // Helper to add a fact
    let add = |pid: Option<&str>,
               fact_text: &str,
               themes: Vec<String>,
               cat: &str,
               lang: Option<&str>,
               tags: Vec<String>,
               conf: f64| {
        add_fact_db(
            &db_path_str,
            "global",
            pid,
            fact_text,
            themes,
            cat,
            lang,
            tags,
            conf,
            "public",
            None,
            None,
        )
    };

    // 4. Collect unique dependencies across all projects (deduped by name+source)
    let mut seen_deps: std::collections::HashMap<(String, String), String> =
        std::collections::HashMap::new();
    for proj in &tech_stack.projects {
        for dep in &proj.dependencies {
            seen_deps
                .entry((dep.name.clone(), dep.source.clone()))
                .or_insert_with(|| dep.version.clone());
        }
    }

    // 5. Enrich dependencies via external registry APIs (npm + crates.io + GitHub)
    let enrichment_limit = 30usize;
    let mut enriched_count = 0usize;
    for ((name, source), version) in seen_deps.iter().take(enrichment_limit) {
        let rich_facts = if source == "npm" {
            enricher::enrich_npm(&http_client, name, version).await
        } else if source == "cargo" {
            enricher::enrich_crate(&http_client, name, version).await
        } else {
            vec![]
        };
        for rf in rich_facts {
            let mut tags = rf.tags.clone();
            tags.push(format!("hash:{}", enricher::fact_hash(&rf.content)));
            if add(
                None,
                &rf.content,
                rf.themes,
                rf.category,
                None,
                tags,
                rf.confidence,
            )
            .is_ok()
            {
                facts_inserted += 1;
            }
        }
        enriched_count += 1;
    }

    // 6. Extract knowledge from local documentation files per project
    for proj in &tech_stack.projects {
        let pid = Some(proj.project_name.as_str());
        let proj_lang = if proj.language.is_empty() {
            None
        } else {
            Some(proj.language.as_str())
        };

        if let Ok(root) = std::fs::canonicalize(&proj.root_path) {
            // ── README: section headings with full paragraph bodies + code snippets ──
            for readme_name in &["README.md", "readme.md", "README", "readme"] {
                let readme_path = root.join(readme_name);
                if let Ok(content) = std::fs::read_to_string(&readme_path) {
                    // Extract section content (heading + paragraph body up to 400 chars)
                    let mut current_heading: Option<String> = None;
                    let mut current_body: Vec<&str> = Vec::new();
                    let mut section_count = 0usize;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
                            if let Some(ref heading) = current_heading
                                && section_count < 8
                                && !current_body.is_empty()
                            {
                                let body_text: String = current_body
                                    .iter()
                                    .filter(|l| !l.trim().is_empty())
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let excerpt: String = body_text.chars().take(400).collect();
                                if excerpt.len() > 20 {
                                    add(
                                        pid,
                                        &format!(
                                            "Docs ({}) — **{}**\n{}",
                                            proj.project_name, heading, excerpt
                                        ),
                                        vec![
                                            "documentation".to_string(),
                                            "project".to_string(),
                                            proj.project_name.clone(),
                                        ],
                                        "documentation",
                                        proj_lang,
                                        vec![proj.project_name.clone(), "readme".to_string()],
                                        0.8,
                                    )
                                    .ok();
                                    facts_inserted += 1;
                                    section_count += 1;
                                }
                            }
                            current_heading =
                                Some(trimmed.trim_start_matches('#').trim().to_string());
                            current_body.clear();
                        } else if current_heading.is_some() {
                            current_body.push(line);
                        }
                    }
                    // Extract fenced code blocks as snippets (first 3)
                    let mut in_block = false;
                    let mut block_lang = String::new();
                    let mut block_lines: Vec<&str> = Vec::new();
                    let mut snippet_count = 0;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("```") {
                            if in_block {
                                if !block_lines.is_empty() && snippet_count < 3 {
                                    let code = block_lines.join("\n");
                                    let preview: String = code.chars().take(300).collect();
                                    let bl = if block_lang.is_empty() {
                                        "code".to_string()
                                    } else {
                                        block_lang.clone()
                                    };
                                    add(
                                        pid,
                                        &format!(
                                            "Snippet ({}) — {} example:\n```{}\n{}\n```",
                                            proj.project_name, bl, bl, preview
                                        ),
                                        vec![
                                            "snippet".to_string(),
                                            "project".to_string(),
                                            proj.project_name.clone(),
                                        ],
                                        "snippet",
                                        proj_lang,
                                        vec![proj.project_name.clone(), bl.clone()],
                                        0.75,
                                    )
                                    .ok();
                                    facts_inserted += 1;
                                    snippet_count += 1;
                                }
                                block_lines.clear();
                                block_lang.clear();
                                in_block = false;
                            } else {
                                in_block = true;
                                block_lang = trimmed.trim_start_matches('`').trim().to_string();
                            }
                        } else if in_block {
                            block_lines.push(line);
                        }
                        if snippet_count >= 3 {
                            break;
                        }
                    }
                    break; // only process first found README
                }
            }

            // ── CHANGELOG: extract version sections as structured facts ──
            for changelog_name in &["CHANGELOG.md", "changelog.md", "CHANGES.md"] {
                let cl_path = root.join(changelog_name);
                if let Ok(content) = std::fs::read_to_string(&cl_path) {
                    let mut current_version: Option<String> = None;
                    let mut current_body: Vec<String> = Vec::new();
                    let mut version_count = 0usize;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        let is_version_heading = (trimmed.starts_with("## ")
                            || trimmed.starts_with("# "))
                            && (trimmed.contains('[')
                                || trimmed.chars().any(|c| c.is_ascii_digit()));
                        if is_version_heading {
                            if let Some(ref ver) = current_version
                                && version_count < 3
                                && !current_body.is_empty()
                            {
                                let body_text = current_body.join("\n");
                                let (cat, conf) = categorize_changelog_body(&body_text);
                                let excerpt: String = body_text.chars().take(600).collect();
                                add(
                                    pid,
                                    &format!(
                                        "Changelog ({}) — {}\n{}",
                                        proj.project_name, ver, excerpt
                                    ),
                                    vec![
                                        "changelog".to_string(),
                                        "project".to_string(),
                                        proj.project_name.clone(),
                                        cat.to_string(),
                                    ],
                                    cat,
                                    proj_lang,
                                    vec![proj.project_name.clone(), "changelog".to_string()],
                                    conf,
                                )
                                .ok();
                                facts_inserted += 1;
                                version_count += 1;
                            }
                            current_version =
                                Some(trimmed.trim_start_matches('#').trim().to_string());
                            current_body.clear();
                        } else if current_version.is_some() && !trimmed.is_empty() {
                            current_body.push(line.to_string());
                        }
                    }
                    break;
                }
            }

            // ── ARCHITECTURE.md: section headings with full paragraph bodies ──
            for arch_name in &["ARCHITECTURE.md", "architecture.md", "DESIGN.md"] {
                let arch_path = root.join(arch_name);
                if let Ok(content) = std::fs::read_to_string(&arch_path) {
                    let mut current_heading: Option<String> = None;
                    let mut current_body: Vec<&str> = Vec::new();
                    let mut section_count = 0usize;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
                            if let Some(ref heading) = current_heading
                                && section_count < 6
                                && !current_body.is_empty()
                            {
                                let body_text: String = current_body
                                    .iter()
                                    .filter(|l| !l.trim().is_empty())
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let excerpt: String = body_text.chars().take(400).collect();
                                if excerpt.len() > 20 {
                                    add(
                                        pid,
                                        &format!(
                                            "Architecture ({}) — **{}**\n{}",
                                            proj.project_name, heading, excerpt
                                        ),
                                        vec![
                                            "architecture".to_string(),
                                            "project".to_string(),
                                            proj.project_name.clone(),
                                        ],
                                        "architecture",
                                        proj_lang,
                                        vec![proj.project_name.clone(), "architecture".to_string()],
                                        0.85,
                                    )
                                    .ok();
                                    facts_inserted += 1;
                                    section_count += 1;
                                }
                            }
                            current_heading =
                                Some(trimmed.trim_start_matches('#').trim().to_string());
                            current_body.clear();
                        } else if current_heading.is_some() {
                            current_body.push(line);
                        }
                    }
                    break;
                }
            }
        }
    }

    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": id,
        "projects_analyzed": tech_stack.projects.len(),
        "languages_detected": tech_stack.detected_languages,
        "unique_deps_enriched": enriched_count,
        "facts_inserted": facts_inserted,
    })))
}

/// Classify a changelog body section and return (category, confidence).
fn categorize_changelog_body(body: &str) -> (&'static str, f64) {
    let lo = body.to_lowercase();
    if lo.contains("breaking")
        || lo.contains("migration")
        || lo.contains("removed")
        || lo.contains("deprecated")
    {
        ("breaking_change", 0.88)
    } else if lo.contains("security") || lo.contains("vulnerability") || lo.contains("cve") {
        ("security", 0.92)
    } else if lo.contains("fix") || lo.contains("bug") || lo.contains("patch") {
        ("known_bug", 0.78)
    } else if lo.contains("perf")
        || lo.contains("optim")
        || lo.contains("faster")
        || lo.contains("speed")
    {
        ("performance", 0.78)
    } else {
        ("documentation", 0.75)
    }
}

// ---------------------------------------------------------------------------
// Knowledge — List / Search Global Knowledge facts
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct KnowledgeQuery {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default = "default_knowledge_limit")]
    limit: usize,
    #[serde(default)]
    offset: usize,
}

fn default_knowledge_limit() -> usize {
    50
}

async fn list_knowledge_facts(
    State(state): State<SharedState>,
    Query(q): Query<KnowledgeQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = q.workspace_id.as_deref().unwrap_or("global");
    let facts = storage.list_facts(
        ws_id,
        q.project_id.as_deref(),
        q.query.as_deref(),
        q.theme.as_deref(),
        q.category.as_deref(),
        q.limit,
        q.offset,
    )?;
    let total = storage.count_facts(
        ws_id,
        q.project_id.as_deref(),
        q.query.as_deref(),
        q.theme.as_deref(),
        q.category.as_deref(),
    )?;
    Ok(Json(serde_json::json!({
        "facts": facts,
        "total": total,
        "limit": q.limit,
        "offset": q.offset,
    })))
}

/// POST /api/v1/knowledge — manually add a fact to the knowledge base
#[derive(Deserialize)]
struct CreateFactBody {
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    fact: String,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default = "default_category")]
    category: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default = "default_confidence")]
    confidence: f64,
    #[serde(default = "default_fact_sensitivity")]
    sensitivity: String,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
}
fn default_category() -> String {
    "general".to_string()
}
fn default_confidence() -> f64 {
    0.8
}
fn default_fact_sensitivity() -> String {
    "public".to_string()
}

async fn create_knowledge_fact(
    State(state): State<SharedState>,
    Json(body): Json<CreateFactBody>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let ws_id = body.workspace_id.as_deref().unwrap_or("global");
    let id = brainiak_memory::add_fact_db(
        &db_path,
        ws_id,
        body.project_id.as_deref(),
        &body.fact,
        body.themes,
        &body.category,
        body.language.as_deref(),
        body.tags,
        body.confidence,
        &body.sensitivity,
        body.session_id.as_deref(),
        body.source_url.as_deref(),
    )?;
    Ok(Json(serde_json::json!({"ok": true, "id": id})))
}

// ---------------------------------------------------------------------------
// Knowledge — Import documentation from URL or raw content
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct DocImportBody {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default = "default_doc_category")]
    category: String,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    source: Option<String>,
}

fn default_doc_category() -> String {
    "documentation".to_string()
}

async fn import_documentation(
    State(state): State<SharedState>,
    Json(body): Json<DocImportBody>,
) -> ApiResult<Value> {
    let (text, source, title) = if let Some(ref url_val) = body.url {
        let resp = reqwest::get(url_val).await.map_err(ApiError::from)?;
        let text = resp.text().await.map_err(ApiError::from)?;
        let parsed = reqwest::Url::parse(url_val).ok();
        let default_source = parsed.as_ref().and_then(|u| u.host_str()).unwrap_or("url");
        let default_title = parsed.as_ref().map(|_| url_val.as_str());
        (
            text,
            body.source.unwrap_or_else(|| default_source.to_string()),
            body.title.or_else(|| default_title.map(|s| s.to_string())),
        )
    } else if let Some(ref content) = body.content {
        (
            content.clone(),
            body.source.unwrap_or_else(|| "manual".to_string()),
            body.title,
        )
    } else {
        return Err(ApiError(anyhow::anyhow!("url or content required")));
    };

    let fact_text = if let Some(ref t) = title {
        format!("{}\n{}", t, text)
    } else {
        text
    };

    let db_path = state
        .base_dir
        .join("auth.db")
        .to_string_lossy()
        .into_owned();
    let ws_id = body.workspace_id.as_deref().unwrap_or("global");
    let id = brainiak_memory::add_fact_db(
        &db_path,
        ws_id,
        body.project_id.as_deref(),
        &fact_text,
        body.themes,
        &body.category,
        None,
        vec![source],
        0.85,
        "public",
        None,
        body.url.as_deref(),
    )?;
    Ok(Json(serde_json::json!({"ok": true, "id": id})))
}

// ---------------------------------------------------------------------------
// Knowledge — Sessions
// ---------------------------------------------------------------------------

async fn list_knowledge_sessions(
    State(state): State<SharedState>,
    Query(ws): Query<WorkspaceQuery>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let workspace_id = ws.workspace.as_deref().unwrap_or("global");
    let sessions = list_sessions_db(&db_path, workspace_id)?;
    let items: Vec<Value> = sessions
        .into_iter()
        .map(|(id, updated_at, count)| {
            serde_json::json!({
                "session_id": id,
                "updated_at": updated_at,
                "fact_count": count,
            })
        })
        .collect();
    Ok(Json(
        serde_json::json!({"workspace_id": workspace_id, "sessions": items }),
    ))
}

#[derive(Deserialize)]
struct WorkspaceQuery {
    #[serde(default)]
    workspace: Option<String>,
}

#[derive(Deserialize)]
struct SessionPath {
    session_id: String,
}

async fn get_knowledge_session(
    State(state): State<SharedState>,
    Path(SessionPath { session_id }): Path<SessionPath>,
    Query(ws): Query<WorkspaceQuery>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let workspace_id = ws.workspace.as_deref().unwrap_or("global");
    let facts = get_session_facts_db(&db_path, workspace_id, &session_id)?;
    let items: Vec<Value> = facts
        .into_iter()
        .map(|f| {
            serde_json::json!({
                "id": f.id,
                "fact": f.fact,
                "themes": f.themes,
                "category": f.category,
                "confidence": f.confidence,
                "session_id": f.session_id,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "session_id": session_id,
        "workspace_id": workspace_id,
        "facts": items,
    })))
}

// ---------------------------------------------------------------------------
// Ops — Index rebuild, Graph rebuild, Doctor
// ---------------------------------------------------------------------------

async fn ops_rebuild_index(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let workspace_exists = {
        let storage = state.get_storage()?;
        storage.get_workspace(&id)?.is_some()
    };
    if !workspace_exists {
        return Err(ApiError(anyhow::anyhow!("workspace not found: {id}")));
    }
    let manager = brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), &id)
        .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?;
    let engine = {
        let storage = state.get_storage()?;
        AppService::configured_embedding_engine(&storage, &id, None, false)
            .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?
    };
    let job = AppService::rebuild_manager_index_with_engine(&id, &manager, engine, false)
        .await
        .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?;
    let snapshot = manager.snapshot();

    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": id,
        "files": job.files_indexed,
        "symbols": job.symbols_found,
        "revision": manager.status().revision,
        "freshness": manager.status().freshness,
        "embedding_manifest": snapshot.manifest,
    })))
}

async fn ops_index_status(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let manager = brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), &id)
        .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?;
    let status = manager.status();
    let snapshot = manager.snapshot();
    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": id,
        "files": snapshot.index.files.len(),
        "symbols": snapshot.index.symbols.len(),
        "revision": status.revision,
        "freshness": status.freshness,
        "pending_files": status.pending_files,
        "last_success_unix_ms": status.last_success_unix_ms,
        "stale_reason": status.stale_reason,
        "ann_generation": status.ann_generation,
        "ann_pending": status.ann_pending,
        "ann_ready": status.ann_ready,
        "graph_pending": status.graph_pending,
        "graph_ready": status.graph_ready,
        "graph_error": status.graph_error,
        "embedding_manifest": snapshot.manifest,
    })))
}

async fn ops_rebuild_graph(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let (index, db_path, workspace_id) = {
        let index = load_workspace_index(&state, &id)?;
        let db_path = state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned();
        (index, db_path, id.clone())
    };

    let memory = load_graph_db(&db_path, &workspace_id).unwrap_or(brainiak_memory::MemoryGraph {
        raw_events: vec![],
        episodes: vec![],
        facts: vec![],
        themes: vec![],
    });
    let graph = brainiak_graph::build_workspace_graph(&workspace_id, &index, &memory);

    let node_count = graph.nodes.len();
    let edge_count = graph.edges.len();

    // Persist nodes and edges to storage using the same pattern as the CLI.
    {
        let storage = state.get_storage()?;
        let now = Utc::now().to_rfc3339();
        for node in &graph.nodes {
            let stored = brainiak_storage::StoredGraphNode {
                id: node.id.clone(),
                workspace_id: node.workspace_id.clone(),
                kind: format!("{:?}", node.kind).to_lowercase(),
                label: node.label.clone(),
                path: node.path.clone(),
                evidence_level: format!("{:?}", node.evidence_level).to_lowercase(),
                metadata_json: node.metadata.to_string(),
                updated_at: now.clone(),
            };
            storage.upsert_graph_node(&stored).unwrap_or(());
        }
        for edge in &graph.edges {
            let stored = brainiak_storage::StoredGraphEdge {
                id: edge.id.clone(),
                workspace_id: edge.workspace_id.clone(),
                source_id: edge.source_id.clone(),
                target_id: edge.target_id.clone(),
                kind: format!("{:?}", edge.kind).to_lowercase(),
                weight: edge.weight,
                metadata_json: edge.metadata.to_string(),
                created_at: now.clone(),
            };
            storage.upsert_graph_edge(&stored).unwrap_or(());
        }
    }

    invalidate_graph_cache(&state, Some(&workspace_id));

    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": workspace_id,
        "nodes": node_count,
        "edges": edge_count,
    })))
}

// ---------------------------------------------------------------------------
// Knowledge deduplication
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct DedupQuery {
    #[serde(default)]
    workspace: Option<String>,
}

async fn find_knowledge_duplicates(
    State(state): State<SharedState>,
    Query(q): Query<DedupQuery>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let ws_id = q.workspace.as_deref().unwrap_or("global");
    let groups = find_duplicate_facts_db(&db_path, ws_id)?;
    let groups_json: Vec<Value> = groups
        .into_iter()
        .map(|facts| {
            let ids: Vec<String> = facts.iter().map(|f| f.id.clone()).collect();
            let items: Vec<Value> = facts.into_iter().map(|f| {
                json!({
                    "id": f.id,
                    "fact": f.fact,
                    "themes": f.themes,
                    "category": f.category,
                    "confidence": f.confidence,
                })
            }).collect();
            json!({
                "fact_text": items.first().map(|i| i["fact"].as_str().unwrap_or("").to_string()).unwrap_or_default(),
                "ids": ids,
                "items": items,
            })
        })
        .collect();
    Ok(Json(json!({
        "workspace_id": ws_id,
        "duplicate_groups": groups_json,
        "group_count": groups_json.len(),
    })))
}

#[derive(Deserialize)]
struct MergeDedupBody {
    workspace: Option<String>,
    keep_id: String,
    merge_ids: Vec<String>,
}

async fn merge_knowledge_duplicates(
    State(state): State<SharedState>,
    Json(body): Json<MergeDedupBody>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let ws_id = body.workspace.as_deref().unwrap_or("global");
    merge_duplicate_facts_db(&db_path, ws_id, &body.keep_id, &body.merge_ids)?;
    Ok(Json(json!({"ok": true, "merged": body.merge_ids.len()})))
}

async fn ops_doctor(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let workspaces = storage.list_workspaces().unwrap_or_default();
    let mut checks = Vec::new();

    // Check API key
    checks.push(json!({ "check": "api_key", "ok": true, "detail": "API key present" }));

    // Check each workspace
    for ws in &workspaces {
        let index_path = state
            .base_dir
            .join("workspaces")
            .join(&ws.id)
            .join("index.json");
        let has_index = index_path.exists();
        checks.push(json!({
            "check": format!("workspace.{}.index", ws.id),
            "ok": has_index,
            "detail": if has_index { "index.json present" } else { "no index — run ops/index" }
        }));
    }

    // Check backup dir
    let backup_dir = state.base_dir.join("backups");
    checks.push(json!({
        "check": "backup_dir",
        "ok": backup_dir.exists(),
        "detail": if backup_dir.exists() { "backup dir exists" } else { "no backups yet" }
    }));

    // Count providers
    let provider_count = storage.list_model_providers().map(|v| v.len()).unwrap_or(0);
    checks.push(json!({
        "check": "model_providers",
        "ok": provider_count > 0,
        "detail": format!("{provider_count} provider(s) registered")
    }));

    let all_ok = checks.iter().all(|c| c["ok"].as_bool().unwrap_or(false));

    Ok(Json(json!({
        "status": if all_ok { "healthy" } else { "degraded" },
        "checks": checks,
        "workspace_count": workspaces.len(),
    })))
}

// ---------------------------------------------------------------------------
// Approvals (AGE-2501)
// ---------------------------------------------------------------------------

async fn get_pending_approvals_handler() -> ApiResult<Value> {
    let pending = brainiak_agents::get_pending_approvals();
    let items: Vec<Value> = pending
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "agent_id": r.agent_id,
                "tool_name": r.tool_name,
                "arguments": r.arguments,
                "reason": r.reason,
                "workspace_id": r.workspace_id,
                "created_at": r.created_at.to_rfc3339(),
                "status": format!("{:?}", r.status),
            })
        })
        .collect();
    Ok(Json(json!({ "requests": items, "count": items.len() })))
}

#[derive(Deserialize)]
struct ResolveApprovalBody {
    approved: bool,
}

async fn resolve_approval_handler(
    Path(id): Path<String>,
    Json(body): Json<ResolveApprovalBody>,
) -> Result<Json<Value>, ApiError> {
    match brainiak_agents::resolve_approval(&id, body.approved) {
        Ok(_) => Ok(Json(json!({ "status": "resolved" }))),
        Err(e) => Err(ApiError(anyhow::anyhow!(e))),
    }
}

async fn ops_audit_knowledge(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;

    let total_facts: i64 = storage
        .query_one("SELECT COUNT(*) FROM memory_facts", &[])
        .unwrap_or(0);

    let facts_without_themes: i64 = storage
        .query_one(
            "SELECT COUNT(*) FROM memory_facts WHERE themes='[]' OR themes IS NULL",
            &[],
        )
        .unwrap_or(0);

    let facts_no_workspace: i64 = storage
        .query_one(
            "SELECT COUNT(*) FROM memory_facts WHERE workspace_id='' OR workspace_id IS NULL",
            &[],
        )
        .unwrap_or(0);

    let dup_facts: i64 = storage.query_one(
        "SELECT COUNT(*) FROM (SELECT fact FROM memory_facts GROUP BY fact HAVING COUNT(*) > 1)", &[],
    ).unwrap_or(0);

    let categories = storage
        .query_map(
            "SELECT category, COUNT(*) as c FROM memory_facts GROUP BY category",
            &[],
            |row| {
                let cat: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok(json!({"category": cat, "count": count}))
            },
        )
        .unwrap_or_default();

    Ok(Json(json!({
        "total_facts": total_facts,
        "facts_without_themes": facts_without_themes,
        "facts_without_workspace": facts_no_workspace,
        "duplicate_facts": dup_facts,
        "categories": categories,
    })))
}

// ---------------------------------------------------------------------------
// Subagents — IDE file browser (VS Code / Cursor / Windsurf agents)
// ---------------------------------------------------------------------------

/// Safe base directories for agent file access.
fn safe_agent_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = vec![];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".agents"));
        dirs.push(
            home.join("AppData")
                .join("Roaming")
                .join("Code - Insiders")
                .join("User")
                .join("prompts"),
        );
        dirs.push(
            home.join("AppData")
                .join("Roaming")
                .join("Code")
                .join("User")
                .join("prompts"),
        );
        dirs.push(
            home.join("AppData")
                .join("Roaming")
                .join("Cursor")
                .join("User")
                .join("prompts"),
        );
        // Linux/macOS paths
        dirs.push(
            home.join(".config")
                .join("Code")
                .join("User")
                .join("prompts"),
        );
        dirs.push(
            home.join(".config")
                .join("Code - Insiders")
                .join("User")
                .join("prompts"),
        );
    }
    dirs
}

fn is_safe_path(path: &std::path::Path) -> bool {
    let safe = safe_agent_dirs();
    safe.iter().any(|base| path.starts_with(base))
}

#[derive(serde::Serialize)]
struct IdeAgentFile {
    path: String,
    name: String,
    dir: String,
    size: u64,
    ide: String,
}

fn detect_ide_from_path(path: &str) -> String {
    if path.contains("Code - Insiders") {
        "vscode-insiders".into()
    } else if path.contains("Cursor") {
        "cursor".into()
    } else if path.contains("Windsurf") {
        "windsurf".into()
    } else if path.contains("Code") && !path.contains("Insiders") {
        "vscode".into()
    } else {
        "local".into()
    }
}

async fn list_ide_agent_files() -> ApiResult<Value> {
    let dirs = safe_agent_dirs();
    let mut files: Vec<IdeAgentFile> = vec![];

    for base in &dirs {
        if !base.exists() {
            continue;
        }
        // Walk the directory recursively up to 4 levels deep.
        let walker = walkdir::WalkDir::new(base).max_depth(4);
        for entry in walker.into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                let path = entry.path();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or_default();
                if matches!(ext, "md" | "json" | "yaml" | "yml" | "toml" | "txt") {
                    let path_str = path.to_string_lossy().to_string();
                    let ide = detect_ide_from_path(&path_str);
                    files.push(IdeAgentFile {
                        path: path_str.clone(),
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        dir: path.parent().unwrap_or(path).to_string_lossy().to_string(),
                        size: entry.metadata().map(|m| m.len()).unwrap_or(0),
                        ide,
                    });
                }
            }
        }
    }

    files.sort_by(|a, b| a.ide.cmp(&b.ide).then(a.path.cmp(&b.path)));
    Ok(Json(
        serde_json::json!({ "files": files, "count": files.len() }),
    ))
}

#[derive(Deserialize)]
struct FilePathQuery {
    path: String,
}

async fn read_ide_agent_file(Query(q): Query<FilePathQuery>) -> ApiResult<Value> {
    let path = std::path::PathBuf::from(&q.path);
    if !is_safe_path(&path) {
        return Err(ApiError(anyhow::anyhow!(
            "path not in allowed directories: {}",
            q.path
        )));
    }
    if !path.exists() {
        return Err(ApiError(anyhow::anyhow!("file not found: {}", q.path)));
    }
    let content = std::fs::read_to_string(&path)?;
    Ok(Json(
        serde_json::json!({ "path": q.path, "content": content }),
    ))
}

#[derive(Deserialize)]
struct WriteFileRequest {
    path: String,
    content: String,
}

async fn write_ide_agent_file(Json(req): Json<WriteFileRequest>) -> ApiResult<Value> {
    let path = std::path::PathBuf::from(&req.path);
    if !is_safe_path(&path) {
        return Err(ApiError(anyhow::anyhow!(
            "path not in allowed directories: {}",
            req.path
        )));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &req.content)?;
    Ok(Json(
        serde_json::json!({ "ok": true, "path": req.path, "bytes": req.content.len() }),
    ))
}

// ---------------------------------------------------------------------------
// Settings — key-value store for dashboard configuration
// ---------------------------------------------------------------------------

async fn get_settings(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let keys = [
        "setting.startup_mode",
        "setting.terminal_app",
        "setting.theme",
        "setting.embedding_provider",
        "setting.embedding_model",
        "setting.backup_schedule",
        "setting.tray_enabled",
        "setting.password_hash",
    ];
    let mut map = serde_json::Map::new();
    for key in &keys {
        if let Ok(Some(val)) = storage.get_config(key) {
            // Never expose the password hash
            if *key == "setting.password_hash" {
                map.insert("password_set".to_string(), json!(true));
            } else {
                let short_key = key.strip_prefix("setting.").unwrap_or(key);
                map.insert(short_key.to_string(), json!(val));
            }
        }
    }
    if !map.contains_key("password_set") {
        map.insert("password_set".to_string(), json!(false));
    }
    Ok(Json(Value::Object(map)))
}

#[derive(Deserialize)]
struct SaveSettingsRequest {
    startup_mode: Option<String>,
    terminal_app: Option<String>,
    #[allow(dead_code)]
    theme: Option<String>,
    backup_schedule: Option<String>,
    tray_enabled: Option<bool>,
    new_password: Option<String>,
    current_password: Option<String>,
}

async fn save_settings(
    State(state): State<SharedState>,
    Json(req): Json<SaveSettingsRequest>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;

    // Handle password change separately — require current password if one is set.
    if let Some(ref new_pw) = req.new_password {
        let existing_hash = storage.get_config("setting.password_hash").ok().flatten();
        if let Some(ref hash) = existing_hash {
            let current = req.current_password.as_deref().unwrap_or("");
            if !verify_password(current, hash).map_err(ApiError::from)? {
                return Err(ApiError(anyhow::anyhow!("incorrect current password")));
            }
        }
        let new_hash = hash_password(new_pw).map_err(ApiError::from)?;
        storage.put_config("setting.password_hash", &new_hash)?;
    }

    if let Some(ref v) = req.startup_mode {
        storage.put_config("setting.startup_mode", v)?;
    }
    if let Some(ref v) = req.terminal_app {
        storage.put_config("setting.terminal_app", v)?;
    }
    if let Some(ref v) = req.backup_schedule {
        storage.put_config("setting.backup_schedule", v)?;
    }
    if let Some(v) = req.tray_enabled {
        storage.put_config("setting.tray_enabled", if v { "true" } else { "false" })?;
    }

    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------------------------------------------------------------------------
// App router
// ---------------------------------------------------------------------------

/// Build the Axum router with CORS and Bearer-token auth middleware.
pub fn build_router(state: SharedState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::predicate(|origin, _| {
            let Ok(origin) = origin.to_str() else {
                return false;
            };
            let is_loopback_http = ["http://localhost:", "http://127.0.0.1:"]
                .iter()
                .any(|prefix| origin.starts_with(prefix))
                && origin.rsplit(':').next().is_some_and(|port| {
                    !port.is_empty() && port.chars().all(|c| c.is_ascii_digit())
                });
            is_loopback_http
                || matches!(
                    origin,
                    "tauri://localhost" | "https://tauri.localhost" | "http://tauri.localhost"
                )
        }))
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

    let router = Router::new()
        // Health and local-key bootstrap (public — not behind auth)
        .route("/api/v1/health", get(health))
        .route("/api/v1/auth-status", get(auth_status))
        .route("/api/v1/version", get(api_version))
        .route("/api/v1/local-key", get(local_key))
        // Workspaces
        .route(
            "/api/v1/workspaces",
            get(list_workspaces).post(create_workspace),
        )
        .route(
            "/api/v1/workspaces/{id}",
            get(get_workspace).delete(delete_workspace),
        )
        .route(
            "/api/v1/workspaces/{id}/api-key",
            post(create_workspace_api_key).delete(revoke_workspace_api_key),
        )
        // Per-record deletion (UX-2402)
        .route(
            "/api/v1/workspaces/{id}/memory/episodes/{episode_id}",
            delete(delete_episode),
        )
        .route(
            "/api/v1/workspaces/{id}/memory/facts/{fact_id}",
            delete(delete_fact),
        )
        .route(
            "/api/v1/workspaces/{id}/conversations/{conv_id}",
            delete(delete_conversation),
        )
        // Model providers
        .route("/api/v1/providers", get(list_providers).post(add_provider))
        .route(
            "/api/v1/providers/{id}",
            get(get_provider).delete(delete_provider),
        )
        .route("/api/v1/providers/{id}/test", post(test_provider))
        .route("/api/v1/providers/{id}/models", get(list_provider_models))
        .route("/api/v1/models/catalog", get(model_catalog))
        .route(
            "/api/v1/models/catalog/{model_id}",
            get(model_catalog_entry),
        )
        .route("/api/v1/models/installed", get(installed_models))
        .route("/api/v1/models/recommendations", get(model_recommendations))
        .route("/api/v1/models/benchmarks", get(model_benchmark_runs))
        .route(
            "/api/v1/models/benchmarks/record",
            post(record_model_benchmark),
        )
        .route(
            "/api/v1/models/benchmarks/{run_id}/status",
            post(promote_model_benchmark),
        )
        .route("/api/v1/models/{model_id}/install", post(install_model))
        .route(
            "/api/v1/models/{model_id}/recipes/{recipe_id}/artifacts",
            post(register_model_artifact),
        )
        .route("/api/v1/models/{model_id}/update", post(update_model))
        .route(
            "/api/v1/models/{model_id}/enabled/{enabled}",
            post(update_model_enabled),
        )
        .route(
            "/api/v1/models/{model_id}/runtime/{action}",
            post(load_or_unload_model),
        )
        .route("/api/v1/models/{model_id}/benchmark", post(benchmark_model))
        .route("/api/v1/models/{model_id}", delete(delete_model))
        .route("/api/v1/model-stacks", get(list_model_stacks))
        .route("/api/v1/model-stacks/preview", post(preview_model_stack))
        .route("/api/v1/model-stacks/activate", post(activate_model_stack))
        .route(
            "/api/v1/model-stacks/deactivate",
            post(deactivate_model_stack),
        )
        .route("/api/v1/model-progress/{request_id}", get(model_progress))
        .route("/api/v1/runtimes", get(runtime_discovery))
        .route("/api/v1/runtime-guides", get(runtime_provisioning_guide))
        // Subagents
        .route(
            "/api/v1/subagents",
            get(list_subagents).post(create_subagent),
        )
        // Context
        .route("/api/v1/context/prepare", post(prepare_context))
        .route("/api/v1/context/orientation/{id}", get(get_orientation))
        .route("/api/v1/search/symbol", get(search_workspace_symbols))
        .route("/api/v1/search/files", get(search_workspace_files))
        // Graph
        .route("/api/v1/graph/{id}", get(get_graph))
        // Backup
        .route("/api/v1/backup/run", post(run_backup))
        .route("/api/v1/backup/{id}/list", get(list_backups))
        .route("/api/v1/backup/{id}/restore", post(restore_backup))
        // Audit
        .route("/api/v1/audit", get(list_audit_events))
        .route("/api/v1/audit/export", get(export_audit_csv))
        // Memory
        .route(
            "/api/v1/memory/{workspace_id}/episodes",
            get(list_memory_episodes),
        )
        .route("/api/v1/memory/{workspace_id}/record", post(record_memory))
        .route(
            "/api/v1/memory/{workspace_id}/embed",
            post(embed_workspace_memory),
        )
        // Embedding configuration
        .route("/api/v1/embedding/configure", post(configure_embedding))
        // Ops — command execution
        .route(
            "/api/v1/ops/index/{id}",
            get(ops_index_status).post(ops_rebuild_index),
        )
        .route("/api/v1/ops/graph/{id}", post(ops_rebuild_graph))
        .route("/api/v1/ops/doctor", get(ops_doctor))
        .route("/api/v1/ops/knowledge/audit", get(ops_audit_knowledge))
        .route(
            "/api/v1/ops/knowledge/populate/{id}",
            post(ops_populate_global_knowledge),
        )
        .route(
            "/api/v1/knowledge",
            get(list_knowledge_facts).post(create_knowledge_fact),
        )
        .route("/api/v1/knowledge/import/docs", post(import_documentation))
        .route("/api/v1/knowledge/sessions", get(list_knowledge_sessions))
        .route(
            "/api/v1/knowledge/sessions/{session_id}",
            get(get_knowledge_session),
        )
        .route(
            "/api/v1/knowledge/dedup/find",
            get(find_knowledge_duplicates),
        )
        .route(
            "/api/v1/knowledge/dedup/merge",
            post(merge_knowledge_duplicates),
        )
        // TechStack
        .route("/api/v1/techstack", get(list_all_techstacks))
        .route(
            "/api/v1/techstack/{workspace_id}",
            get(get_techstack).post(analyze_and_store_techstack),
        )
        .route(
            "/api/v1/techstack/{workspace_id}/detect",
            post(detect_techstack),
        )
        // Projects (Phase 8)
        .route("/api/v1/projects", get(list_projects_api))
        .route("/api/v1/projects/discover", get(discover_candidates_api))
        .route("/api/v1/projects/confirm", post(confirm_projects_api))
        // Conversations (Phase 8)
        .route(
            "/api/v1/event-memory/{workspace_id}",
            get(list_event_memory_api),
        )
        .route("/api/v1/conversations", get(list_conversations_api))
        .route(
            "/api/v1/conversations/search",
            get(search_conversations_api),
        )
        .route(
            "/api/v1/conversations/import",
            post(import_conversations_api),
        )
        .route(
            "/api/v1/conversations/sources",
            get(list_conversation_sources_api),
        )
        .route(
            "/api/v1/conversations/sync-vscode",
            post(sync_vscode_chats_api),
        )
        .route(
            "/api/v1/conversations/{conversation_id}/messages",
            get(list_conversation_messages_api),
        )
        // Skills (Phase 8)
        .route("/api/v1/skills/{workspace_id}", get(list_skills_api))
        // Subagents — IDE file browser
        .route("/api/v1/subagents/ide-files", get(list_ide_agent_files))
        .route(
            "/api/v1/subagents/ide-file",
            get(read_ide_agent_file).put(write_ide_agent_file),
        )
        // Approvals (AGE-2501)
        .route(
            "/api/v1/approvals/pending",
            get(get_pending_approvals_handler),
        )
        .route("/api/v1/approvals/{id}", post(resolve_approval_handler))
        // Policies (Sprint 26)
        .route("/api/v1/policies", get(list_policies).post(create_policy))
        .route(
            "/api/v1/policies/{id}",
            put(update_policy).delete(delete_policy),
        )
        .route("/api/v1/policies/test", post(test_policy))
        // Telemetry (Sprint 26)
        .route("/api/v1/telemetry/status", get(telemetry_status))
        .route("/api/v1/telemetry/config", post(telemetry_config))
        // Settings
        .route("/api/v1/settings", get(get_settings).put(save_settings))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .layer(CompressionLayer::new())
        .layer(cors)
        .with_state(state);

    // Dashboard SPA fallback (only when static assets are present).
    // Registered after state extraction: ServeDir is stateless.
    let mut router = router;
    if let Some(serve_dir) = dashboard_fallback() {
        router = router.fallback_service(serve_dir);
    }
    router
}
/// Returns a fallback service that serves the bundled dashboard SPA when the
/// static assets are available next to the running binary (or in
/// `~/.brainiak/dashboard`). This lets the CLI-only install (`brainiak.exe`)
/// expose the full dashboard in a browser, without requiring the Tauri
/// desktop binary — useful on machines where Defender ASR blocks unsigned
/// desktop executables by hash but allow-lists the CLI.
fn dashboard_fallback() -> Option<ServeDir<SetStatus<ServeFile>>> {
    let candidates = [
        // 1. Next to the running binary (e.g. ~/.cargo/bin/dashboard/)
        std::env::current_exe().ok()?.parent()?.join("dashboard"),
        // 2. Standard data dir
        dirs::home_dir()?.join(".brainiak").join("dashboard"),
    ];
    for dir in candidates {
        let index = dir.join("index.html");
        if index.is_file() {
            eprintln!(
                "brainiak-api: dashboard found at {} — serving UI at http://127.0.0.1:7747/",
                dir.display()
            );
            // SPA fallback: unknown paths render index.html (client-side routing).
            // index.html is served without auth; API routes stay protected.
            return Some(
                ServeDir::new(&dir)
                    .append_index_html_on_directories(true)
                    .not_found_service(ServeFile::new(index)),
            );
        }
    }
    None
}

/// Start the API server on the given address.
/// Prints the API key to stderr so the CLI operator can configure clients.
pub async fn serve(state: SharedState, addr: &str) -> Result<()> {
    let _key = state.api_key.clone();
    eprintln!("brainiak-api: listening on http://{addr}");
    // SECURITY: API key is never printed to stderr (ARC-2401).
    //          Retrieve it via the Tauri command layer or read auth.db.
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
        (Arc::new(state), key, dir)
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
    async fn create_workspace_rejects_empty_identity() {
        let (state, key, _dir) = test_state().await;
        let app = build_router(state);
        let workspace = serde_json::json!({
            "id": "",
            "name": "",
            "roots": [""],
            "storage_mode": "local_only",
            "runtime_mode": "external_ide_subagent",
            "created_at": Utc::now().to_rfc3339()
        });
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/workspaces")
            .header("authorization", bearer(&key))
            .header("content-type", "application/json")
            .body(Body::from(workspace.to_string()))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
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
            certificate_pins: vec![],
            verify_tls: true,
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

    #[tokio::test]
    async fn test_concurrent_requests_dont_block() {
        let (state, _key, _dir) = test_state().await;

        let start = std::time::Instant::now();
        let handles: Vec<_> = (0..10)
            .map(|_| {
                let state = Arc::clone(&state);
                tokio::spawn(async move {
                    // Each request gets its own connection from the pool
                    let storage = state.get_storage().unwrap();
                    storage.list_workspaces().unwrap()
                })
            })
            .collect();

        for handle in handles {
            let result = tokio::time::timeout(std::time::Duration::from_secs(2), handle).await;
            assert!(result.is_ok(), "concurrent request timed out");
        }

        let elapsed = start.elapsed();
        // Should complete much faster than serialized
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "concurrent requests took too long: {elapsed:?}"
        );
    }
}
