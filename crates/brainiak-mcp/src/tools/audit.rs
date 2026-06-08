//! Brainiak MCP — Audit and health-check tools.
//!
//! This module contains the MCP tools related to auditing and diagnostics:
//!   - `run_doctor`         – Health checks on Brainiak MCP server
//!   - `search_audit_log`   – Search workspace audit log
//!   - `list_subagents`     – List configured subagent profiles
//!   - `configure_subagent` – Save/update a subagent profile

use crate::{brainiak_home_base, get_str_param};
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_memory::hybrid_search_episodes;

/// `run_doctor` – Run health checks on the Brainiak MCP server.
pub fn run_doctor_tool(request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let storage = brainiak_storage::Storage::open(db_path)?;
    let workspaces = storage.list_workspaces()?;
    let providers = storage.list_model_providers()?;
    let mut checks: Vec<serde_json::Value> = Vec::new();
    // Check database
    checks.push(serde_json::json!({
        "check": "database",
        "ok": true,
        "detail": format!("SQLite at {}", db_path),
    }));
    // Check workspaces
    checks.push(serde_json::json!({
        "check": "workspaces",
        "ok": !workspaces.is_empty(),
        "detail": format!("{} workspace(s) configured", workspaces.len()),
    }));
    // Check model providers
    checks.push(serde_json::json!({
        "check": "model_providers",
        "ok": !providers.is_empty(),
        "detail": format!("{} provider(s) registered", providers.len()),
    }));
    // Check memory (via search on a dummy query)
    let memory_ok =
        hybrid_search_episodes(db_path, &request.workspace_id, "__doctor_probe__", None, 1).is_ok();
    checks.push(serde_json::json!({
        "check": "memory_search",
        "ok": memory_ok,
        "detail": if memory_ok { "hybrid search operational" } else { "search unavailable" },
    }));
    // Check backup key
    let home = brainiak_home_base();
    let key_path = home.join("secrets").join("backup.key");
    checks.push(serde_json::json!({
        "check": "backup_key",
        "ok": key_path.exists(),
        "detail": if key_path.exists() { "backup key present" } else { "no backup key found" },
    }));
    // Check git availability
    let git_ok = std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok();
    checks.push(serde_json::json!({
        "check": "git",
        "ok": git_ok,
        "detail": if git_ok { "git available" } else { "git not found in PATH" },
    }));
    let all_ok = checks.iter().all(|c| c["ok"].as_bool().unwrap_or(false));
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "status": if all_ok { "healthy" } else { "degraded" },
            "checks": checks,
            "workspace_count": workspaces.len(),
            "provider_count": providers.len(),
        }),
    })
}

/// `search_audit_log` – Search the workspace audit log.
pub fn search_audit_log_tool(request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let query = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as u32;
    let storage = brainiak_storage::Storage::open(db_path)?;
    let limit_usize = limit as usize;
    let events = storage.list_audit_events(&request.workspace_id, limit_usize)?;
    let results: Vec<_> = events
        .into_iter()
        .filter(|e| {
            query.is_empty()
                || e.event_type.to_lowercase().contains(&query.to_lowercase())
                || e.detail.to_lowercase().contains(&query.to_lowercase())
        })
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "event_type": e.event_type,
                "workspace_id": e.workspace_id,
                "detail": e.detail,
                "actor": e.actor,
                "decision": e.decision,
                "created_at": e.created_at,
            })
        })
        .collect();
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "results": results,
            "count": results.len(),
            "query": query,
        }),
    })
}

/// `list_subagents` – List configured subagent profiles for the workspace.
pub fn list_subagents_tool(request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let storage = brainiak_storage::Storage::open(db_path)?;
    let profiles = storage.list_subagent_profiles(&request.workspace_id)?;
    let results: Vec<_> = profiles
        .into_iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "provider_kind": p.provider_kind,
                "workspace_id": p.workspace_id,
                "profile": serde_json::from_str::<serde_json::Value>(&p.profile_json).unwrap_or_default(),
                "created_at": p.created_at,
                "updated_at": p.updated_at,
            })
        })
        .collect();
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "subagents": results,
            "count": results.len(),
        }),
    })
}

/// `configure_subagent` – Save or update a subagent profile.
pub fn configure_subagent_tool(request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let profile_id = get_str_param(request, "profile_id")?;
    let provider_kind = request
        .args
        .get("provider_kind")
        .and_then(|v| v.as_str())
        .unwrap_or("copilot");
    let profile_json = request
        .args
        .get("profile")
        .map(|v| v.to_string())
        .unwrap_or_else(|| "{}".to_string());
    if !profile_json.is_empty() && profile_json != "{}" {
        serde_json::from_str::<serde_json::Value>(&profile_json)
            .map_err(|e| anyhow::anyhow!("invalid profile JSON: {}", e))?;
    }
    let storage = brainiak_storage::Storage::open(db_path)?;
    let now = chrono::Utc::now().to_rfc3339();
    let profile = brainiak_storage::StoredSubagentProfile {
        id: profile_id.to_string(),
        provider_kind: provider_kind.to_string(),
        workspace_id: request.workspace_id.clone(),
        profile_json,
        created_at: now.clone(),
        updated_at: now,
    };
    storage.save_subagent_profile(&profile)?;
    // Also generate IDE config files if requested
    let install = request
        .args
        .get("install")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if install {
        use std::path::Path;
        let profile = brainiak_subagents::generate_profile_global(
            profile_id,
            provider_kind,
            &request.workspace_id,
            brainiak_subagents::ModelStrategy::Manual,
        );
        let root = Path::new(&profile.workspace);
        let _ = brainiak_subagents::install_profile(&profile, root, false);
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "configured": true,
            "profile_id": profile_id,
            "provider_kind": provider_kind,
            "installed": install,
        }),
    })
}
