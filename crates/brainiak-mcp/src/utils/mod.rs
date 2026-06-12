//! Brainiak MCP — Utility helpers.
//!
//! Shared, stateless helpers used across the MCP crate:
//! - Path resolution (brainiak home, memory, audit, db)
//! - CWD / workspace / project detection
//! - Embedding query fallback
//! - Policy loading
//! - Display path formatting
//! - Project root prefix resolution

pub mod detect;

// Re-export detection helpers at the `utils` level for convenience
pub use detect::{load_workspace_policy_from_storage, make_display_paths, project_root_prefix};

/// Attempt to compute a query embedding using whatever embedding provider is
/// configured for the workspace. Returns `None` on any error (missing config,
/// network failure, etc.) so callers can gracefully fall back to BM25-only
/// search.
pub async fn try_embed_query(db_path: &str, query: &str) -> Option<Vec<f32>> {
    use brainiak_models::{EmbeddingRequest, create_client};
    use brainiak_storage::{Storage, stored_to_provider_config};

    let storage = Storage::open(db_path).ok()?;
    let provider_id = storage.get_embedding_provider_id().ok()??;
    let model = storage
        .get_embedding_model()
        .ok()
        .flatten()
        .unwrap_or_else(|| "text-embedding-3-small".to_string());
    let stored = storage.get_model_provider(&provider_id).ok()??;
    let config = stored_to_provider_config(&stored)?;
    let client = create_client(config).ok()?;
    let req = EmbeddingRequest {
        model,
        input: vec![query.to_string()],
    };
    let resp = client.embed(req).await.ok()?;
    resp.embeddings.into_iter().next()
}

// ---------------------------------------------------------------------------
// Cross-platform path helpers — derive default file paths from brainiak home
// ---------------------------------------------------------------------------

pub fn brainiak_home_base() -> std::path::PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(|h| std::path::Path::new(&h).join(".brainiak"))
        .unwrap_or_else(|_| std::path::PathBuf::from(".brainiak"))
}

pub fn default_memory_path(workspace_id: &str) -> String {
    brainiak_home_base()
        .join("workspaces")
        .join(workspace_id)
        .join("memory.json")
        .to_string_lossy()
        .into_owned()
}

pub fn default_global_memory_path() -> String {
    brainiak_home_base()
        .join("global")
        .join("memory.json")
        .to_string_lossy()
        .into_owned()
}

pub fn default_audit_path() -> String {
    brainiak_home_base()
        .join("audit")
        .join("audit.log")
        .to_string_lossy()
        .into_owned()
}

pub fn default_db_path() -> String {
    brainiak_home_base()
        .join("auth.db")
        .to_string_lossy()
        .into_owned()
}

/// Constant-time string comparison to prevent timing attacks.
/// Does NOT short-circuit on length mismatch.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let len = a.len().max(b.len());
    let diff = (0..len).fold(0u8, |acc, i| {
        acc | (a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0))
    });
    diff == 0 && a.len() == b.len()
}
