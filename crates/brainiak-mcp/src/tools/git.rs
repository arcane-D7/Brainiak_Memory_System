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
    let record_event = request
        .args
        .get("record_event")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let state = brainiak_git::git_status_summary(&repo_path)?;
    // Record the observation to event memory (only if record_event is true)
    if record_event
        && let Err(e) = record_event_db(
            db_path,
            &request.workspace_id,
            resolved_project_id,
            "git.state",
            "mcp",
            serde_json::json!({
                "branch": state.branch,
                "is_dirty": state.is_dirty,
                "is_staged": state.is_staged,
                "has_untracked": state.has_untracked,
                "has_conflicts": state.has_conflicts,
                "changed_files_count": state.changed_files.len(),
            }),
            "internal",
        )
    {
        eprintln!("audit WARN: failed to record git.state: {}", e);
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(state)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;

    fn make_request(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test-workspace".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test-req-id".to_string(),
        }
    }

    #[test]
    fn test_git_status_in_git_repo() {
        // Use CARGO_MANIFEST_DIR to get an absolute path to the workspace root
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        // brainiak-mcp is at crates/brainiak-mcp, go up twice to workspace root
        let repo_path = std::path::Path::new(manifest_dir)
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".to_string());
        let request = make_request(
            "git_status",
            serde_json::json!({
                "repo_path": repo_path,
            }),
        );
        let result = git_status_tool(&request, ":memory:", None);
        assert!(result.is_ok(), "git_status_tool failed: {:?}", result.err());
        let response = result.unwrap();
        assert!(response.ok);
        // In a git repo, branch is never empty
        assert!(
            !response.output["branch"].as_str().unwrap_or("").is_empty(),
            "expected a branch name, got empty"
        );
        // is_dirty should be a proper boolean
        assert!(
            response.output["is_dirty"].is_boolean(),
            "is_dirty must be a boolean, got {:?}",
            response.output["is_dirty"]
        );
        assert!(
            response.output["is_staged"].is_boolean(),
            "is_staged must be a boolean"
        );
        assert!(
            response.output["has_untracked"].is_boolean(),
            "has_untracked must be a boolean"
        );
        assert!(
            response.output["has_conflicts"].is_boolean(),
            "has_conflicts must be a boolean"
        );
    }

    #[test]
    fn test_git_status_nonexistent_repo() {
        // Non-existent path should fail gracefully with an error
        let request = make_request(
            "git_status",
            serde_json::json!({
                "repo_path": "/nonexistent/path/xyz12345",
            }),
        );
        let result = git_status_tool(&request, ":memory:", None);
        // git2::Repository::open() will fail, so this returns an error
        assert!(result.is_err(), "expected error for nonexistent repo path");
    }
}
