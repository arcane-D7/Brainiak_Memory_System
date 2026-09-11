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

// ---------------------------------------------------------------------------
// Model control plane discovery (Sprint 73)
