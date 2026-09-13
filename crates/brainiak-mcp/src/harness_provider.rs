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
    /// Locked db_path — model-supplied `db_path` args are REJECTED
    /// (audit F1: a prompt-injected model must not redirect storage).
    db_path: String,
    /// Workspace policy enforced before every dispatch (audit F1).
    policy: brainiak_policy::WorkspacePolicy,
    /// Optional audit log sink path (opened lazily per call — rusqlite
    /// Connection is not Sync).
    audit_db_path: Option<String>,
}

impl McpToolProvider {
    /// Build a provider over the canonical registry (all 25+ tools).
    ///
    /// `db_path` is the auth.db FILE path (the same convention the MCP
    /// tools use). Loads the workspace policy from storage when available;
    /// falls back to the permissive default for fresh installs.
    pub fn canonical(index: Arc<brainiak_indexer::IndexOutput>, db_path: String) -> Self {
        // Audit fix: use the global storage pool — a raw Storage::open here
        // runs migrate() (writes) against the auth.db the API server holds,
        // deadlocking the handler when invoked from inside the server.
        let storage = brainiak_storage::get_storage(&db_path).ok();
        let storage_usable = storage.as_ref().map_or(false, |s| {
            s.lock()
                .map(|guard| guard.list_workspaces().is_ok())
                .unwrap_or(false)
        });
        let policy = if storage_usable {
            storage
                .as_ref()
                .and_then(|s| s.lock().ok())
                .and_then(|guard| guard.list_policies().ok())
                .and_then(|rows| rows.first().cloned())
                .and_then(|row| serde_json::from_value(row).ok())
                .unwrap_or_default()
        } else {
            brainiak_policy::WorkspacePolicy::default()
        };
        let audit_db_path = storage_usable.then(|| db_path.clone());
        Self {
            registry: Arc::new(crate::build_registry()),
            index,
            db_path,
            policy,
            audit_db_path,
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
            policy: brainiak_policy::WorkspacePolicy::default(),
            audit_db_path: None,
        }
    }

    /// Override the enforced policy (tests, CLI flags).
    pub fn with_policy(mut self, policy: brainiak_policy::WorkspacePolicy) -> Self {
        self.policy = policy;
        self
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

        // ── Policy gate (audit F1): same evaluation as brainiak-agents.
        let decision =
            brainiak_policy::evaluate_tool(&request.tool, &request.workspace_id, &self.policy);
        match &decision.decision {
            brainiak_core::PolicyDecisionKind::Deny { reason, .. } => {
                return Err(ToolProviderError::Failed(format!(
                    "policy denied tool '{}': {reason}",
                    request.tool
                )));
            }
            brainiak_core::PolicyDecisionKind::Ask { reason, .. } => {
                // Harness runs are headless — Ask resolves to deny with a
                // clear reason (approval flows are an MCP/API surface).
                return Err(ToolProviderError::Failed(format!(
                    "policy requires approval for '{}': {reason} — use the MCP server or dashboard for interactive approval",
                    request.tool
                )));
            }
            // Sandbox/Redact/LocalOnly/Allow all proceed — the MCP JSON-RPC
            // path applies the same semantics at the handler layer.
            _ => {}
        }

        // ── db_path lockdown (audit F1): the configured path always wins;
        // model-supplied db_path args are ignored.
        let db_path = self.db_path.clone();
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
        let outcome_status = match &result {
            Some(Ok(r)) if r.ok => "success",
            _ => "error",
        };
        // Audit event per harness tool call (audit F1) — best effort via
        // the storage pool (no raw open: same deadlock risk as canonical).
        if let Some(db) = &self.audit_db_path
            && let Ok(storage) = brainiak_storage::get_storage(db)
            && let Ok(guard) = storage.lock()
        {
            let _ = guard.put_config(
                &format!("harness_tool_event:{}", uuid::Uuid::new_v4().simple()),
                &serde_json::json!({
                    "tool": request.tool,
                    "workspace_id": request.workspace_id,
                    "status": outcome_status,
                    "duration_ms": duration_ms,
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                })
                .to_string(),
            );
        }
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
