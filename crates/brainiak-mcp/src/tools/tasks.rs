//! Task and policy tools.
//!
//! Handlers:
//!   - `run_task`            -- Execute a sandboxed task after policy evaluation
//!   - `list_allowed_tasks`  -- List built-in and custom tasks available

use crate::utils::{default_db_path, load_workspace_policy_from_storage};
use crate::{get_str_param, utils};
use anyhow::Result;
use brainiak_audit::{append_event, append_event_db};
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_memory::{record_event, record_event_db};
use brainiak_policy::evaluate_task;
use brainiak_sandbox::run_task_with_custom;

/// `run_task` -- Execute a sandboxed task after policy evaluation.
pub fn run_task_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    let task_id = get_str_param(request, "task_id")?;
    let args = request
        .args
        .get("args")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(utils::default_db_path);
    let cwd = request
        .args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            brainiak_storage::Storage::open(&db_path)
                .and_then(|s| s.resolve_workspace_root(&request.workspace_id))
                .unwrap_or_else(|_| {
                    std::env::current_dir()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|_| ".".to_string())
                })
        });
    let memory_path = request
        .args
        .get("memory_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| utils::default_memory_path(&request.workspace_id));
    let audit_path = request
        .args
        .get("audit_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(utils::default_audit_path);

    // Load custom tasks from storage so users can extend the built-in list.
    let custom_tasks = (|| -> Result<Vec<brainiak_sandbox::CustomTask>> {
        let storage = brainiak_storage::Storage::open(&db_path)?;
        storage.load_custom_tasks(&request.workspace_id)
    })()
    .unwrap_or_default();

    // Load actual per-workspace policy from SQLite, fall back to default.
    let policy = utils::load_workspace_policy_from_storage(&db_path, &request.workspace_id);
    let decision = evaluate_task(task_id, &args.to_string(), &policy);
    if !matches!(decision.decision, brainiak_core::PolicyDecisionKind::Allow) {
        if let Err(e) = append_event_db(
            &db_path,
            "task_denied",
            &request.workspace_id,
            &decision.reason,
            "mcp",
            "deny",
        ) {
            eprintln!("audit WARN: failed to log task_denied: {}", e);
        }
        if let Err(e) = append_event(
            &audit_path,
            "task_denied",
            &request.workspace_id,
            &decision.reason,
        ) {
            eprintln!("audit WARN: failed to flat-file log task_denied: {}", e);
        }
        if let Err(e) = record_event(
            &memory_path,
            &request.workspace_id,
            "security.denied",
            serde_json::json!({"task": task_id}),
        ) {
            eprintln!("audit WARN: failed to record security.denied: {}", e);
        }
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({"decision": decision}),
        });
    }
    let result = run_task_with_custom(task_id, &args, &cwd, &custom_tasks)?;
    if let Err(e) = append_event_db(
        &db_path,
        "task_executed",
        &request.workspace_id,
        task_id,
        "mcp",
        "allow",
    ) {
        eprintln!("audit WARN: failed to log task_executed: {}", e);
    }
    if let Err(e) = append_event(&audit_path, "task_executed", &request.workspace_id, task_id) {
        eprintln!("audit WARN: failed to flat-file log task_executed: {}", e);
    }
    if let Err(e) = record_event_db(
        &db_path,
        &request.workspace_id,
        resolved_project_id,
        "task.executed",
        "mcp",
        serde_json::json!({"task": task_id, "status": result.status}),
        "internal",
    ) {
        eprintln!("audit WARN: failed to record task.executed: {}", e);
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(result)?,
    })
}

/// `list_allowed_tasks` -- List built-in and custom tasks available.
pub fn list_allowed_tasks_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);
    let _policy = load_workspace_policy_from_storage(&db_path, &request.workspace_id);
    let builtin = vec![
        serde_json::json!({"id": "lint", "description": "Run linter", "requires_approval": false}),
        serde_json::json!({"id": "test", "description": "Run tests", "requires_approval": false}),
        serde_json::json!({"id": "build", "description": "Build project", "requires_approval": false}),
        serde_json::json!({"id": "format", "description": "Format code", "requires_approval": false}),
        serde_json::json!({"id": "audit", "description": "Run security audit", "requires_approval": true}),
    ];
    let custom_tasks =
        brainiak_storage::Storage::open(&db_path)?.load_custom_tasks(&request.workspace_id)?;
    let mut all = builtin;
    for ct in custom_tasks {
        all.push(serde_json::json!({"id": ct.id, "description": format!("Custom task: {}", ct.command), "requires_approval": false}));
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({"tasks": all}),
    })
}
