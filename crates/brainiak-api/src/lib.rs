mod enricher;
pub mod plugin_dispatch;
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
    get_session_facts_db, hybrid_search_episodes, list_sessions_db, load_graph_db,
    store_episode_embedding,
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
        // UX-2703: route the HITL approval queue through SQLite so pending
        // approvals survive a server restart.
        brainiak_agents::set_approval_db_path(db_path_str);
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
    // User-provided override: if BRAINIAK_API_KEY is set, it becomes THE key.
    // This is the explicit "hardcoded key" path for power users and CI — the
    // server rotates the stored key to match, so `brainiak api-key` returns
    // the same value afterwards (single source of truth stays the DB).
    if let Ok(custom) = std::env::var("BRAINIAK_API_KEY") {
        let custom = custom.trim().to_string();
        if !custom.is_empty() {
            let enc_key = load_or_create_api_encryption_key(base_dir)?;
            let (nonce, ciphertext) = brainiak_core::crypto::encrypt(&enc_key, &custom)
                .map_err(|e| anyhow::anyhow!("failed to encrypt api key: {e}"))?;
            storage.put_config(
                "api_key_enc",
                &base64::engine::general_purpose::STANDARD.encode(ciphertext),
            )?;
            storage.put_config(
                "api_key_nonce",
                &base64::engine::general_purpose::STANDARD.encode(nonce),
            )?;
            // Remove any legacy plaintext row.
            storage.delete_config("api_key")?;
            eprintln!("brainiak-api: using API key from BRAINIAK_API_KEY env override");
            return Ok(custom);
        }
    }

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

    // Tell the user exactly how to fix the 401 instead of a bare "unauthorized".
    let body = json!({
        "error": "unauthorized",
        "hint": "get your API key by running: brainiak api-key  (or set BRAINIAK_API_KEY before starting the server)",
        "header_format": "Authorization: Bearer <key>"
    });
    (
        StatusCode::UNAUTHORIZED,
        [(
            "WWW-Authenticate",
            "Bearer realm=\"brainiak\", charset=\"UTF-8\"",
        )],
        Json(body),
    )
        .into_response()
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

// S90-001 wave 2: IndexerError conversion removed — converted read handlers
// go through the storage bridge. MemoryError conversion retained because
// write handlers (record_event, knowledge dedup/import, ops) still call
// brainiak_memory directly (writes are out of wave 2 scope).
impl From<brainiak_memory::MemoryError> for ApiError {
    fn from(err: brainiak_memory::MemoryError) -> Self {
        ApiError(anyhow::anyhow!("{err}"))
    }
}

type ApiResult<T> = std::result::Result<Json<T>, ApiError>;

// ---------------------------------------------------------------------------
// Handlers — one module per resource domain (modularity audit 2026-09-11).
// Each module pulls shared types via the prelude + `use super::*`.
// ---------------------------------------------------------------------------

#[path = "handlers/mod.rs"]
mod handlers;

use handlers::*;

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
        // Modules (S86-005): installed module inventory for the UI surfaces
        .route(
            "/api/v1/modules",
            get(handlers::modules::list_installed_modules),
        )
        // Marketplace catalog (S89-004): official + external registry index
        .route(
            "/api/v1/marketplace/catalog",
            get(handlers::marketplace::marketplace_catalog),
        )
        .route(
            "/api/v1/marketplace/install",
            post(handlers::marketplace::marketplace_install),
        )
        // Views (S88-005): resolved navigation + routes for the shell
        .route(
            "/api/v1/views",
            get(handlers::view_resolution::resolve_views),
        )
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
        .route("/api/v1/providers/{id}/chat", post(provider_chat))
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
        .route("/api/v1/harness/run", post(handlers::harness::harness_run))
        .route(
            "/api/v1/harness/sessions",
            get(handlers::harness::harness_sessions),
        )
        .route(
            "/api/v1/harness/capabilities",
            get(handlers::harness::harness_capabilities),
        )
        .route(
            "/api/v1/harness/sessions/{session_id}/events",
            get(handlers::harness::harness_session_events),
        )
        .route(
            "/api/v1/harness/sessions/{session_id}/events/stream",
            get(handlers::harness::harness_session_events_stream),
        )
        .route("/api/v1/context/orientation/{id}", get(get_orientation))
        // PII redaction overrides (UX-2801)
        .route("/api/v1/context/pii-override", post(add_pii_override))
        .route(
            "/api/v1/context/pii-override/{workspace}",
            get(list_pii_overrides),
        )
        .route(
            "/api/v1/context/pii-override/{workspace}/{id}",
            delete(remove_pii_override),
        )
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
        // Agent runtime control (UX-2702)
        .route("/api/v1/agents/running", get(list_running_agents_handler))
        .route("/api/v1/agents/{id}/cancel", post(cancel_agent_handler))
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
        // Unknown /api/* paths get a JSON 404 with route hints (very common
        // first-run mistake, e.g. /api/health instead of /api/v1/health);
        // everything else falls through to the SPA (client-side routing).
        router = router.route(
            "/api/{*rest}",
            get(api_not_found)
                .post(api_not_found)
                .put(api_not_found)
                .delete(api_not_found),
        );
        router = router.fallback_service(serve_dir);
    } else {
        // No dashboard bundled: unknown paths get a helpful 404 for /api/*
        // (wrong route) and a plain 404 elsewhere.
        router = router.fallback(api_not_found);
    }
    router
}

/// Fallback for unknown paths when the dashboard is not bundled.
/// Distinguishes "wrong API route" (very common first-run mistake —
/// e.g. /api/health instead of /api/v1/health) from other 404s.
async fn api_not_found(req: Request<Body>) -> Response {
    let path = req.uri().path().to_string();
    let (status, body) = if path.starts_with("/api/") {
        (
            StatusCode::NOT_FOUND,
            json!({
                "error": "not found",
                "path": path,
                "hint": "common routes: /api/v1/health, /api/v1/workspaces, /api/v1/models/catalog, /api/v1/version (all /api/v1 routes need 'Authorization: Bearer <key>' — run: brainiak api-key)"
            }),
        )
    } else {
        (
            StatusCode::NOT_FOUND,
            json!({ "error": "not found", "path": path }),
        )
    };
    (status, Json(body)).into_response()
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
pub async fn serve(state: SharedState, addr: &str) -> Result<()> {
    eprintln!("brainiak-api: listening on http://{addr}");
    // SECURITY: API key is never printed to stderr (ARC-2401).
    //          Retrieve it via `brainiak api-key`, the local-key endpoint,
    //          or the Tauri command layer.
    eprintln!("brainiak-api: all /api/v1 routes require 'Authorization: Bearer <key>'");
    eprintln!("brainiak-api: get your key with:  brainiak api-key");
    eprintln!("brainiak-api: dashboard (no key needed): http://127.0.0.1:7747/");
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
    async fn agents_running_lists_registered_agents() {
        let (state, key, _dir) = test_state().await;
        let app = build_router(state);
        let reg = brainiak_agents::register_agent_run("api-agent-1", "ws-1", "test task")
            .expect("register");
        let req = Request::builder()
            .uri("/api/v1/agents/running")
            .header("authorization", bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(
            v["agents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["agent_id"] == "api-agent-1")
        );
        drop(reg);
    }

    #[tokio::test]
    async fn cancel_agent_endpoint_is_idempotent() {
        let (state, key, _dir) = test_state().await;
        let app = build_router(state);
        // Cancel an agent that never ran — must be a 200 noop, not an error.
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/agents/ghost-agent/cancel")
            .header("authorization", bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["status"], "noop");
    }

    #[tokio::test]
    async fn cancel_agent_endpoint_cancels_live_run() {
        let (state, key, _dir) = test_state().await;
        let app = build_router(state);
        let (_reg, _rx) = brainiak_agents::register_agent_run("api-agent-2", "ws-1", "long task")
            .expect("register");
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/agents/api-agent-2/cancel")
            .header("authorization", bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["status"], "cancelled");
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
