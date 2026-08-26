//! Brainiak MCP — Audit and health-check tools.
//!
//! This module contains the MCP tools related to auditing and diagnostics:
//!   - `run_doctor`         – Health checks on Brainiak MCP server
//!   - `search_audit_log`   – Search workspace audit log
//!   - `list_subagents`     – List configured subagent profiles
//!   - `configure_subagent` – Save/update a subagent profile

use crate::{get_str_param, utils};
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
    let home = utils::brainiak_home_base();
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

/// `search_audit_log` – Search the workspace audit log using FTS5 full-text search.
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
        .unwrap_or(50) as usize;
    let storage = brainiak_storage::Storage::open(db_path)?;
    let events = storage.search_audit_events_fts(
        query,
        Some(&request.workspace_id),
        None,
        None,
        None,
        limit,
    )?;
    let results: Vec<_> = events
        .into_iter()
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
        .map(|v| {
            // If profile is a string, use it directly; otherwise serialize the JSON value.
            if let Some(s) = v.as_str() {
                s.to_string()
            } else {
                v.to_string()
            }
        })
        .unwrap_or_else(|| "{}".to_string());

    // Validate profile size limit (64KB)
    const MAX_PROFILE_SIZE: usize = 64 * 1024; // 64KB
    if profile_json.len() > MAX_PROFILE_SIZE {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": format!(
                    "profile too large: {} bytes (max {} bytes)",
                    profile_json.len(),
                    MAX_PROFILE_SIZE
                )
            }),
        });
    }

    if !profile_json.is_empty() && profile_json != "{}" {
        serde_json::from_str::<serde_json::Value>(&profile_json)
            .map_err(|e| anyhow::anyhow!("invalid profile JSON: {}", e))?;
    }

    // Generate a default structured profile if none was provided
    let profile_json = if profile_json.is_empty() || profile_json == "{}" {
        let default_profile = serde_json::json!({
            "model": "copilot",
            "system_prompt": format!("You are a {} subagent.", provider_kind),
            "tools": [],
            "max_turns": 10,
            "temperature": 0.7,
        });
        serde_json::to_string(&default_profile).unwrap_or_else(|_| "{}".to_string())
    } else {
        profile_json
    };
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
    fn test_run_doctor_returns_checks() {
        // Create a temp db so doctor can open and inspect it
        let tmp = std::env::temp_dir().join(format!("brainiak_test_doctor_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("test.db");
        let db_str = db_path.to_string_lossy().to_string();

        // Open storage once to create tables via migration
        let _storage = brainiak_storage::Storage::open(&db_str).unwrap();

        let request = make_request("run_doctor", serde_json::json!({}));
        let result = run_doctor_tool(&request, &db_str);
        let _ = std::fs::remove_dir_all(&tmp);

        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert!(response.output["checks"].is_array());
        assert!(!response.output["checks"].as_array().unwrap().is_empty());
        assert!(response.output["status"].as_str().is_some());
    }

    #[test]
    fn test_search_audit_log_empty_results() {
        let request = make_request("search_audit_log", serde_json::json!({}));
        let result = search_audit_log_tool(&request, ":memory:");
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["count"], 0);
        assert!(response.output["results"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_list_subagents_empty() {
        let request = make_request("list_subagents", serde_json::json!({}));
        let result = list_subagents_tool(&request, ":memory:");
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["count"], 0);
        assert!(response.output["subagents"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_configure_subagent_missing_profile_id() {
        let request = make_request("configure_subagent", serde_json::json!({}));
        let result = configure_subagent_tool(&request, ":memory:");
        assert!(result.is_err());
    }

    #[test]
    fn test_subagent_roundtrip_configure_then_list() {
        // Use a temp file so all calls share the same database.
        let tmp = std::env::temp_dir().join(format!(
            "brainiak_test_subagent_roundtrip_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("test.db");
        let db_str = db_path.to_string_lossy().to_string();

        let ws_id = "test-workspace";

        // First, list should be empty
        let list_req = make_request("list_subagents", serde_json::json!({}));
        let list_res = list_subagents_tool(&list_req, &db_str).unwrap();
        assert!(list_res.ok);
        assert_eq!(list_res.output["count"], 0);

        // Configure a profile
        let cfg_args = serde_json::json!({
            "profile_id": "context-librarian",
            "provider_kind": "copilot",
            "profile": "{\"name\":\"Context Librarian\"}"
        });
        let cfg_req = make_request("configure_subagent", cfg_args);
        let cfg_res = configure_subagent_tool(&cfg_req, &db_str).unwrap();
        assert!(cfg_res.ok);
        assert_eq!(cfg_res.output["configured"], true);
        assert_eq!(cfg_res.output["profile_id"], "context-librarian");

        // Now list should show 1 profile
        let list_req2 = make_request("list_subagents", serde_json::json!({}));
        let list_res2 = list_subagents_tool(&list_req2, &db_str).unwrap();
        assert!(list_res2.ok);
        assert_eq!(list_res2.output["count"], 1);
        let profiles = list_res2.output["subagents"].as_array().unwrap();
        assert_eq!(profiles[0]["id"], "context-librarian");
        assert_eq!(profiles[0]["workspace_id"], ws_id);

        // Configure a second profile
        let cfg_args2 = serde_json::json!({
            "profile_id": "memory-keeper",
            "provider_kind": "copilot",
            "profile": "{\"name\":\"Memory Keeper\"}"
        });
        let cfg_req2 = make_request("configure_subagent", cfg_args2);
        let cfg_res2 = configure_subagent_tool(&cfg_req2, &db_str).unwrap();
        assert!(cfg_res2.ok);

        // List should now show 2 profiles
        let list_req3 = make_request("list_subagents", serde_json::json!({}));
        let list_res3 = list_subagents_tool(&list_req3, &db_str).unwrap();
        assert!(list_res3.ok);
        assert_eq!(list_res3.output["count"], 2);

        // Cleanup
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_list_subagents_isolated_by_workspace() {
        let tmp = std::env::temp_dir().join(format!(
            "brainiak_test_subagent_workspace_isolation_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("test.db");
        let db_str = db_path.to_string_lossy().to_string();

        let configure = |workspace_id: &str, profile_id: &str| {
            configure_subagent_tool(
                &ToolRequest {
                    workspace_id: workspace_id.to_string(),
                    project_id: None,
                    tool: "configure_subagent".to_string(),
                    args: serde_json::json!({
                        "profile_id": profile_id,
                        "provider_kind": "copilot",
                        "profile": {"tools": []}
                    }),
                    request_id: "isolation-test".to_string(),
                },
                &db_str,
            )
            .unwrap();
        };

        configure("workspace-a", "profile-a");
        configure("workspace-b", "profile-b");

        let list_a = list_subagents_tool(
            &ToolRequest {
                workspace_id: "workspace-a".to_string(),
                project_id: None,
                tool: "list_subagents".to_string(),
                args: serde_json::json!({}),
                request_id: "isolation-list-a".to_string(),
            },
            &db_str,
        )
        .unwrap();
        let profiles_a = list_a.output["subagents"].as_array().unwrap();
        assert_eq!(profiles_a.len(), 1);
        assert_eq!(profiles_a[0]["id"], "profile-a");
        assert_eq!(profiles_a[0]["workspace_id"], "workspace-a");

        let list_b = list_subagents_tool(
            &ToolRequest {
                workspace_id: "workspace-b".to_string(),
                project_id: None,
                tool: "list_subagents".to_string(),
                args: serde_json::json!({}),
                request_id: "isolation-list-b".to_string(),
            },
            &db_str,
        )
        .unwrap();
        let profiles_b = list_b.output["subagents"].as_array().unwrap();
        assert_eq!(profiles_b.len(), 1);
        assert_eq!(profiles_b[0]["id"], "profile-b");
        assert_eq!(profiles_b[0]["workspace_id"], "workspace-b");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
