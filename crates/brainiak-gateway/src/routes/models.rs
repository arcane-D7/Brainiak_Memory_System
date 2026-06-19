//! Models list endpoint — `GET /v1/models`.
//!
//! Returns a list of available models in the OpenAI-compatible format.
//!
//! If the gateway has a provider configuration with model aliases, those
//! aliases are returned. Otherwise, models are fetched from the upstream
//! provider and converted to the OpenAI `ModelsResponse` format.

use axum::{extract::State, response::Json};
use serde_json::{Value, json};

use crate::GatewayError;
use crate::providers::PassThroughProvider;

/// `GET /v1/models` — list available models.
///
/// Returns models from the upstream provider in the OpenAI-compatible format:
/// ```json
/// {
///   "object": "list",
///   "data": [
///     { "id": "model-id", "object": "model", "created": 1700000000, "owned_by": "brainiak" }
///   ]
/// }
/// ```
pub async fn list_models(
    State(state): State<crate::SharedState>,
) -> Result<Json<Value>, GatewayError> {
    // If the gateway has a config with aliases, return those
    if let Some(ref config) = state.gateway_config {
        let aliases = crate::aliases::list_aliases(config);
        if !aliases.is_empty() {
            let data: Vec<Value> = aliases
                .iter()
                .map(|a| {
                    json!({
                        "id": a.id,
                        "object": "model",
                        "created": chrono::Utc::now().timestamp(),
                        "owned_by": "brainiak"
                    })
                })
                .collect();

            return Ok(Json(json!({
                "object": "list",
                "data": data
            })));
        }
    }

    // Fall back to fetching models from the upstream provider
    let provider = PassThroughProvider::new(state.provider_config.clone());
    let models = provider.list_models().await?;

    let data: Vec<Value> = models
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "object": "model",
                "created": chrono::Utc::now().timestamp(),
                "owned_by": "brainiak"
            })
        })
        .collect();

    Ok(Json(json!({
        "object": "list",
        "data": data
    })))
}
