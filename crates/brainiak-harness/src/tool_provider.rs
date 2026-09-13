//! Tool provider abstraction (S76-001/S76-002).
//!
//! The harness loop never talks to `brainiak-mcp` directly — it talks to a
//! `ToolProvider`. The MCP-backed implementation lives in `brainiak-mcp`
//! (`mcp_provider` module) and wraps the existing 25+ tool registry, giving
//! the loop the same tools the MCP server serves, with the same policy gate.

use brainiak_core::ToolRequest;
use brainiak_core::ToolResponse;
use serde_json::Value;

/// A tool description surfaced to the model.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// Result of one tool execution.
#[derive(Debug, Clone)]
pub struct ToolExecution {
    pub response: ToolResponse,
    pub duration_ms: u64,
}

/// Errors a provider can surface.
#[derive(Debug, thiserror::Error)]
pub enum ToolProviderError {
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    #[error("tool execution failed: {0}")]
    Failed(String),
}

/// Transport-agnostic tool access for the harness loop.
///
/// Implementations:
/// - `brainiak-mcp::harness_provider::McpToolProvider` — wraps the full MCP
///   tool registry (policy gate included).
/// - Test providers with canned responses.
#[async_trait::async_trait]
pub trait ToolProvider: Send + Sync {
    /// All tools available to the loop (this list is stable for the whole
    /// session — masking is handled by `ToolMask`, never by removing tools).
    fn tools(&self) -> Vec<ToolSpec>;

    /// Execute one tool call. Implementations must run the policy gate
    /// before invoking the handler (parity with the MCP path).
    async fn execute(&self, request: ToolRequest) -> Result<ToolExecution, ToolProviderError>;
}
