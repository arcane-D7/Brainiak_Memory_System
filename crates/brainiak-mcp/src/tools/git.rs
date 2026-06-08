//! Git tools.
//!
//! Handlers:
//!   - `git_status` -- Report git repository state

use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_memory::record_event_db;

/// `git_status` -- Report git repository state.
pub fn git_status_tool(
    request: &ToolRequest,
    db_path: &str,
    resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    let repo_path = request
        .args
        .get("repo_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| ".".to_string());
    let state = brainiak_git::git_state(&repo_path)?;
    // Record the observation to event memory
    if let Err(e) = record_event_db(
        db_path,
        &request.workspace_id,
        resolved_project_id,
        "git.state",
        "mcp",
        serde_json::json!({
            "branch": state.branch,
            "ahead_by": state.ahead_by,
            "behind_by": state.behind_by,
            "changed_files_count": state.changed_files.len(),
            "merge_in_progress": state.merge_in_progress,
        }),
        "internal",
    ) {
        eprintln!("audit WARN: failed to record git.state: {}", e);
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(state)?,
    })
}
