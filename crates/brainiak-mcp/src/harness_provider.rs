//! MCP registry → harness `ToolProvider` adapter (S76-002).
//!
//! The MCP tool registry becomes a transport-agnostic provider: the
//! harness loop reaches all registered tools (policy gate included) via
//! `ToolProvider::execute`, exactly the same handlers the JSON-RPC
//! transport serves.

use crate::registry::ToolRegistry;
use brainiak_harness::tool_provider::{ToolExecution, ToolProvider, ToolProviderError, ToolSpec};
use brainiak_core::ToolRequest;
use std::sync::Arc;

/// Harness provider over the canonical MCP registry.
pub struct McpToolProvider {
    registry: Arc<ToolRegistry>,
    index: Arc<brainiak_indexer::IndexOutput>,
    db_path: String,
}

impl McpToolProvider {
    /// Build a provider over the canonical registry (all 25+ tools).
    pub fn canonical(index: Arc<brainiak_indexer::IndexOutput>, db_path: String) -> Self {
        Self {
            registry: Arc::new(crate::build_registry()),
            index,
            db_path,
        }
    }

    /// Build a provider over a custom registry (tests, restricted sets).
    pub fn with_registry(
        registry: ToolRegistry,
        index: Arc<brainiak_indexer::IndexOutput>,
        db_path: String,
    ) -> Self {
        Self {
            registry: Arc::new(registry),
            index,
            db_path,
        }
    }
}

#[async_trait::async_trait]
impl ToolProvider for McpToolProvider {
    fn tools(&self) -> Vec<ToolSpec> {
        self.registry
            .names()
            .into_iter()
            .filter_map(|name| {
                let meta = self.registry.meta_for(name)?;
                Some(ToolSpec {
                    name: name.to_string(),
                    description: meta.description.clone(),
                    parameters: meta.input_schema.clone(),
                })
            })
            .collect()
    }

    async fn execute(
        &self,
        request: ToolRequest,
    ) -> Result<ToolExecution, ToolProviderError> {
        if !self.registry.names().contains(&request.tool.as_str()) {
            return Err(ToolProviderError::UnknownTool(request.tool.clone()));
        }
        // db_path resolution parity with handle_tool: allow args override.
        let db_path = request
            .args
            .get("db_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.db_path.clone());
        let resolved_pid = crate::resolve_project_id(
            &db_path,
            &request.workspace_id,
            request.project_id.as_deref(),
            None,
        )
        .map_err(|amb| ToolProviderError::Failed(amb.error))?;

        let started = std::time::Instant::now();
        let result = self
            .registry
            .dispatch(
                request.tool.as_str(),
                Arc::new(request.clone()),
                self.index.clone(),
                resolved_pid,
                db_path,
            )
            .await;

        let duration_ms = started.elapsed().as_millis() as u64;
        match result {
            Some(Ok(resp)) => Ok(ToolExecution {
                response: resp,
                duration_ms,
            }),
            Some(Err(e)) => Ok(ToolExecution {
                response: brainiak_core::ToolResponse {
                    ok: false,
                    output: serde_json::json!({ "error": e.to_string() }),
                },
                duration_ms,
            }),
            None => Err(ToolProviderError::UnknownTool(request.tool.clone())),
        }
    }
}

/// Count of public tools served through the provider (regression anchor
/// for the S76-002 manifest-parity requirement).
pub fn public_tool_count(provider: &dyn ToolProvider) -> usize {
    provider.tools().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_registry_reaches_all_tools() {
        let provider = McpToolProvider::canonical(
            Arc::new(empty_index()),
            default_db_path_for_test(),
        );
        let tools = provider.tools();
        assert!(
            tools.len() >= 25,
            "harness must reach the full MCP tool set, got {}",
            tools.len()
        );
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        for expected in [
            "search_workspace",
            "read_file",
            "write_file",
            "prepare_context_pack",
            "search_workspace_memory",
            "terminal_run",
        ] {
            assert!(names.contains(&expected), "missing tool {expected}");
        }
    }

    fn empty_index() -> brainiak_indexer::IndexOutput {
        brainiak_indexer::IndexOutput::default()
    }

    fn default_db_path_for_test() -> String {
        std::env::temp_dir()
            .join(format!("brainiak-harness-test-{}", std::process::id()))
            .to_string_lossy()
            .to_string()
    }
}
