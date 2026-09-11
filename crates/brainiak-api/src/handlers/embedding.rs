//! embedding handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Embedding configuration
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct EmbeddingConfigRequest {
    provider_id: String,
    model: String,
}

pub(crate) async fn configure_embedding(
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
pub(crate) async fn embed_workspace_memory(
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
