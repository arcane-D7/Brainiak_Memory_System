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
pub mod tokens;

// Re-export detection helpers at the `utils` level for convenience
pub use detect::{load_workspace_policy_from_storage, make_display_paths, project_root_prefix};

/// Attempt to compute a query embedding using the configured remote provider.
/// Python compatibility is opt-in; the default never starts Python and falls
/// back to BM25 when remote embedding is unavailable.
pub async fn try_embed_query(db_path: &str, query: &str) -> Option<Vec<f32>> {
    try_embed_query_with_policy(db_path, query, None, false)
        .await
        .and_then(|attempt| attempt.embedding)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct QueryEmbeddingAttempt {
    #[serde(skip_serializing)]
    pub embedding: Option<Vec<f32>>,
    pub selection: String,
    pub reason: String,
    pub native_failure: Option<String>,
    pub python_status: Option<brainiak_models::LocalEmbeddingStatus>,
}

/// Compute a query embedding while honoring an explicit compatibility policy.
pub async fn try_embed_query_with_policy(
    db_path: &str,
    query: &str,
    policy: Option<&str>,
    allow_model_download: bool,
) -> Option<QueryEmbeddingAttempt> {
    use brainiak_models::create_client;
    use brainiak_storage::{Storage, stored_to_provider_config};

    // --- 1) Check EmbeddingCache first ---
    // TODO(Sprint 17.6): Create cache lazily or share it via workspace state.
    let cache_key = query.trim().to_string();
    let cache_path = std::path::Path::new(db_path)
        .parent()
        .map(|p| p.join("embedding_cache.db"))
        .unwrap_or_else(|| std::path::PathBuf::from("embedding_cache.db"));
    let cache_hit = (|| {
        let mut cache = brainiak_memory::EmbeddingCache::new(cache_path.to_str()?).ok()?;
        cache.get(&cache_key)
    })();
    if let Some(embedding) = cache_hit {
        return Some(QueryEmbeddingAttempt {
            embedding: Some(embedding),
            selection: "cache".to_string(),
            reason: "embedding cache hit".to_string(),
            native_failure: None,
            python_status: None,
        });
    }

    // --- 2) Try the configured remote provider ---
    let mut remote_failure = None;
    let remote = async {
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
        let provider = std::sync::Arc::new(brainiak_models::ModelClientEmbeddingProvider::new(
            std::sync::Arc::from(client),
        ));
        let engine = brainiak_models::EmbeddingEngine::new(
            provider,
            brainiak_models::EmbeddingIdentity {
                provider_id: provider_id.clone(),
                provider_kind: "openai_compatible".to_string(),
                model_id: model.clone(),
                model_revision: "remote-provider-config".to_string(),
                vector_space_id: format!("remote:{provider_id}:{model}"),
            },
            1,
        )
        .ok()?;
        let resp = match engine.embed(vec![query.to_string()]).await {
            Ok(response) => response,
            Err(error) => {
                remote_failure = Some(error.to_string());
                return None;
            }
        };
        resp.embeddings.into_iter().next()
    }
    .await;

    if let Some(embedding) = remote {
        cache_embedding(&cache_path, &cache_key, &embedding);
        return Some(QueryEmbeddingAttempt {
            embedding: Some(embedding),
            selection: "remote".to_string(),
            reason: "configured remote embedding provider returned a vector".to_string(),
            native_failure: remote_failure,
            python_status: None,
        });
    }

    // --- 3) Python compatibility fallback (explicit policy only) ---
    let policy = policy.unwrap_or("native_only");
    let allow_python = matches!(policy, "native_then_python" | "python_only");
    if allow_python {
        let provider = std::sync::Arc::new(
            brainiak_models::PythonCompatibilityEmbeddingProvider::new(allow_model_download),
        );
        let status_provider = provider.clone();
        let engine = brainiak_models::EmbeddingEngine::new(
            provider,
            brainiak_models::EmbeddingIdentity {
                provider_id: "python-compatibility".to_string(),
                provider_kind: "python_compatibility".to_string(),
                model_id: "all-MiniLM-L6-v2".to_string(),
                model_revision: "compatibility".to_string(),
                vector_space_id: "python-compatibility:all-MiniLM-L6-v2:384".to_string(),
            },
            1,
        );
        return match engine {
            Ok(engine) => match engine.embed(vec![query.to_string()]).await {
                Ok(response) => {
                    let embedding = response.embeddings.into_iter().next();
                    if let Some(ref embedding) = embedding {
                        cache_embedding(&cache_path, &cache_key, embedding);
                    }
                    Some(QueryEmbeddingAttempt {
                        embedding,
                        selection: "python_compatibility".to_string(),
                        reason: "explicit Python compatibility fallback selected".to_string(),
                        native_failure: remote_failure,
                        python_status: Some(status_provider.status()),
                    })
                }
                Err(error) => Some(QueryEmbeddingAttempt {
                    embedding: None,
                    selection: "bm25".to_string(),
                    reason: format!("explicit Python compatibility fallback failed: {error}"),
                    native_failure: remote_failure,
                    python_status: Some(status_provider.status()),
                }),
            },
            Err(error) => Some(QueryEmbeddingAttempt {
                embedding: None,
                selection: "bm25".to_string(),
                reason: format!("explicit Python compatibility setup failed: {error}"),
                native_failure: remote_failure,
                python_status: Some(status_provider.status()),
            }),
        };
    }

    Some(QueryEmbeddingAttempt {
        embedding: None,
        selection: "bm25".to_string(),
        reason: if policy == "native_only" {
            "native_only policy forbids implicit Python fallback".to_string()
        } else {
            format!("unknown embedding fallback policy '{policy}' forbids Python fallback")
        },
        native_failure: remote_failure,
        python_status: None,
    })
}

fn cache_embedding(cache_path: &std::path::Path, cache_key: &str, embedding: &[f32]) {
    let _ = (|| {
        let mut cache = brainiak_memory::EmbeddingCache::new(cache_path.to_str()?).ok()?;
        cache.put(cache_key, embedding.to_vec()).ok()?;
        Some(())
    })();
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
