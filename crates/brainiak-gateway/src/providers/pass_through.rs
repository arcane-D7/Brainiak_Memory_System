//! Pass-through provider — forwards requests to the upstream provider.
//!
//! This is the simplest provider adapter: it takes a canonical request,
//! converts it to the `brainiak_models::ChatRequest` format, calls the
//! upstream provider via `create_client`, and returns the raw response.
//!
//! No enrichment, redaction, or context compilation happens here (Sprint 29).
//! Those features will be added in Sprints 31-34.

use anyhow::Result;
use brainiak_core::RemoteModelProviderConfig;
use brainiak_models::{ChatMessage, ChatRequest, create_client};
use serde_json::Value;

/// A pass-through provider that forwards requests to the upstream provider.
///
/// This provider does NOT modify the request or response — it simply
/// forwards the request and returns the raw JSON response.
pub struct PassThroughProvider {
    config: RemoteModelProviderConfig,
}

impl PassThroughProvider {
    /// Creates a new pass-through provider from a provider config.
    pub fn new(config: RemoteModelProviderConfig) -> Self {
        Self { config }
    }

    /// Sends a chat request to the upstream provider and returns the raw JSON response.
    ///
    /// The caller is responsible for sanitizing the response (stripping
    /// provider extras) before sending it to Copilot.
    pub async fn chat(
        &self,
        canonical: &crate::canonical::BrainiakCanonicalRequest,
    ) -> Result<Value> {
        let client = create_client(self.config.clone())?;

        // Convert canonical request to brainiak_models::ChatRequest
        let messages: Vec<ChatMessage> = canonical
            .messages
            .iter()
            .map(|m| ChatMessage {
                role: m.role.clone(),
                content: m.content.clone(),
                tool_call_id: m.tool_call_id.clone(),
                tool_calls: m.tool_calls.clone(),
            })
            .collect();

        let request = ChatRequest {
            model: canonical.model.clone(),
            messages,
            temperature: canonical.temperature,
            max_tokens: canonical.max_tokens,
            tools: canonical.tools.as_ref().map(|tools| {
                tools
                    .iter()
                    .map(|t| brainiak_models::ToolSpec {
                        name: t.name.clone(),
                        description: t.description.clone(),
                        parameters: t.parameters.clone(),
                    })
                    .collect()
            }),
            tool_choice: canonical.tool_choice.clone(),
            response_format: canonical.response_format.clone(),
            stream: Some(canonical.stream),
        };

        let response = client.chat(request).await?;
        Ok(response.raw)
    }

    /// Streams a chat request to the upstream provider, returning a channel
    /// receiver that yields text deltas.
    ///
    /// The caller is responsible for formatting the deltas as SSE chunks
    /// before sending them to Copilot.
    pub async fn stream_chat(
        &self,
        canonical: &crate::canonical::BrainiakCanonicalRequest,
    ) -> Result<tokio::sync::mpsc::Receiver<String>> {
        let client = create_client(self.config.clone())?;

        let messages: Vec<ChatMessage> = canonical
            .messages
            .iter()
            .map(|m| ChatMessage {
                role: m.role.clone(),
                content: m.content.clone(),
                tool_call_id: m.tool_call_id.clone(),
                tool_calls: m.tool_calls.clone(),
            })
            .collect();

        let request = ChatRequest {
            model: canonical.model.clone(),
            messages,
            temperature: canonical.temperature,
            max_tokens: canonical.max_tokens,
            tools: canonical.tools.as_ref().map(|tools| {
                tools
                    .iter()
                    .map(|t| brainiak_models::ToolSpec {
                        name: t.name.clone(),
                        description: t.description.clone(),
                        parameters: t.parameters.clone(),
                    })
                    .collect()
            }),
            tool_choice: canonical.tool_choice.clone(),
            response_format: canonical.response_format.clone(),
            stream: Some(true),
        };

        let (tx, rx) = tokio::sync::mpsc::channel(128);

        // Spawn the streaming task
        tokio::spawn(async move {
            if let Err(e) = client.stream_chat(request, tx).await {
                tracing::error!("stream_chat error: {e}");
            }
        });

        Ok(rx)
    }

    /// Lists models from the upstream provider.
    pub async fn list_models(&self) -> Result<Vec<brainiak_models::ModelInfo>> {
        let client = create_client(self.config.clone())?;
        client.list_models().await
    }
}
