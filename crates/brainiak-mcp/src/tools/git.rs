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
    let state = brainiak_git::git_state(&repo_path)?;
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
                "ahead_by": state.ahead_by,
                "behind_by": state.behind_by,
                "changed_files_count": state.changed_files.len(),
                "merge_in_progress": state.merge_in_progress,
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
        // Current workspace IS a git repo, so status should return real data
        let request = make_request(
            "git_status",
            serde_json::json!({
                "repo_path": ".",
            }),
        );
        let result = git_status_tool(&request, ":memory:", None);
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        // In a git repo, branch is never empty
        assert!(
            response.output["branch"].as_str().unwrap_or("").len() > 0,
            "expected a branch name, got empty"
        );
        // repo_path should be set
        assert!(response.output["repo_path"].as_str().unwrap_or("").len() > 0);
    }

    #[test]
    fn test_git_status_nonexistent_repo() {
        // Non-existent path should gracefully default to "unknown" branch
        let request = make_request(
            "git_status",
            serde_json::json!({
                "repo_path": "/nonexistent/path/xyz12345",
            }),
        );
        let result = git_status_tool(&request, ":memory:", None);
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["branch"], "unknown");
    }
}
