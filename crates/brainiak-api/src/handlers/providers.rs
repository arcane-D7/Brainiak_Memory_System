//! providers handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Model providers
// ---------------------------------------------------------------------------

pub(crate) async fn list_providers(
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

pub(crate) async fn add_provider(
    State(state): State<SharedState>,
    Json(config): Json<RemoteModelProviderConfig>,
) -> ApiResult<RemoteModelProviderConfig> {
    validate_provider_config(&config)?;
    let storage = state.get_storage()?;
    storage.save_model_provider(&config_to_stored(&config))?;
    Ok(Json(config))
}

#[derive(Deserialize)]
pub(crate) struct ProviderId {
    id: String,
}

pub(crate) async fn get_provider(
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

pub(crate) async fn delete_provider(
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

pub(crate) async fn test_provider(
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

pub(crate) async fn list_provider_models(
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

/// Chat through a registered provider — S90-003 host-api dispatch for `brainiak model chat`.
/// Streams SSE when `request.stream == Some(true)`; otherwise returns the full response.
pub(crate) async fn provider_chat(
    State(state): State<SharedState>,
    Path(ProviderId { id }): Path<ProviderId>,
    Json(request): Json<brainiak_models::ChatRequest>,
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
    if request.stream == Some(true) {
        // Non-streaming fallback: collect streamed tokens into content.
        // True SSE streaming over the REST boundary is deferred; the CLI
        // consumes this endpoint synchronously for now.
        let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(256);
        let handle = tokio::spawn(async move { client.stream_chat(request, tx).await });
        let mut collected = String::new();
        while let Some(token) = rx.recv().await {
            collected.push_str(&token);
        }
        let response = handle.await.map_err(|e| ApiError(anyhow::anyhow!(e)))??;
        return Ok(Json(serde_json::json!({
            "content": if collected.is_empty() { response.content } else { Some(collected) },
            "tool_calls": response.tool_calls,
            "usage": response.usage,
        })));
    }
    let response = client.chat(request).await?;
    Ok(Json(serde_json::json!({
        "content": response.content,
        "tool_calls": response.tool_calls,
        "usage": response.usage,
        "raw": response.raw,
    })))
}

// ---------------------------------------------------------------------------
// Model control plane discovery (Sprint 73)
