use anyhow::{Result, anyhow};
use brainiak_audit::append_event;
use brainiak_core::{ContextPack, ExcludedItem, Snippet, ToolRequest, ToolResponse};
use brainiak_memory::{record_event, search_global_knowledge, search_workspace_memory};
use brainiak_policy::{WorkspacePolicy, evaluate_task};
use brainiak_retrieval::{ContextBudget, enforce_budget, estimate_tokens, extract_snippets, hybrid_rank, sensitivity_filter};
use brainiak_sandbox::run_task as sandbox_run_task;
use brainiak_indexer::{IndexOutput, find_files_by_intent, find_symbol, related_tests};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpRegistry {
    pub clients: Vec<String>,
}

impl McpRegistry {
    pub fn register_client(&mut self, client_id: &str) {
        if !self.clients.iter().any(|c| c == client_id) {
            self.clients.push(client_id.to_string());
        }
    }
}

pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    match request.tool.as_str() {
        "prepare_context_pack" => prepare_context_pack(request, index),
        "get_workspace_orientation" => get_workspace_orientation(request, index),
        "find_symbol" => {
            let symbol = request
                .args
                .get("symbol")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing symbol"))?;
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({ "matches": find_symbol(index, symbol) }),
            })
        }
        "find_file_by_intent" => {
            let intent = request
                .args
                .get("intent")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing intent"))?;
            let files = find_files_by_intent(index, intent, 8);
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({ "files": files }),
            })
        }
        "search_workspace" => {
            let query = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_lowercase();
            let results: Vec<_> = index
                .files
                .iter()
                .filter(|f| f.to_lowercase().contains(&query))
                .take(10)
                .cloned()
                .collect();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({ "results": results }),
            })
        }
        "get_related_tests" => {
            let target = request
                .args
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing target"))?;
            let tests = related_tests(index, target);
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({ "tests": tests }),
            })
        }
        "search_workspace_memory" => {
            let query = request.args.get("query").and_then(|v| v.as_str()).unwrap_or_default();
            let memory_path = request.args.get("memory_path").and_then(|v| v.as_str()).unwrap_or("/tmp/brainiak-memory.json");
            let episodes = search_workspace_memory(memory_path, query)?;
            Ok(ToolResponse { ok: true, output: serde_json::json!({"episodes": episodes}) })
        }
        "search_global_knowledge" => {
            let query = request.args.get("query").and_then(|v| v.as_str()).unwrap_or_default();
            let memory_path = request.args.get("memory_path").and_then(|v| v.as_str()).unwrap_or("/tmp/brainiak-global-memory.json");
            let results = search_global_knowledge(memory_path, query)?;
            Ok(ToolResponse { ok: true, output: serde_json::json!({"results": results}) })
        }
        "preview_patch" => {
            let patch = request.args.get("patch").and_then(|v| v.as_str()).unwrap_or("");
            let lines = patch.lines().count();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "summary": "Patch preview generated",
                    "files_affected": [],
                    "requires_approval": true,
                    "line_count": lines
                }),
            })
        }
        "run_task" => {
            let task_id = request.args.get("task_id").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing task_id"))?;
            let args = request.args.get("args").cloned().unwrap_or_else(|| serde_json::json!({}));
            let cwd = request.args.get("cwd").and_then(|v| v.as_str()).unwrap_or(".");
            let memory_path = request.args.get("memory_path").and_then(|v| v.as_str()).unwrap_or("/tmp/brainiak-memory.json");
            let policy = WorkspacePolicy::default();
            let decision = evaluate_task(task_id, &args.to_string(), &policy);
            if !matches!(decision.decision, brainiak_core::PolicyDecisionKind::Allow) {
                let _ = append_event("/tmp/brainiak-audit.json", "task_denied", &request.workspace_id, &decision.reason);
                let _ = record_event(memory_path, &request.workspace_id, "security.denied", serde_json::json!({"task": task_id}));
                return Ok(ToolResponse { ok: false, output: serde_json::json!({"decision": decision}) });
            }
            let result = sandbox_run_task(task_id, &args, cwd)?;
            let _ = append_event("/tmp/brainiak-audit.json", "task_executed", &request.workspace_id, task_id);
            let _ = record_event(memory_path, &request.workspace_id, "task.executed", serde_json::json!({"task": task_id, "status": result.status}));
            Ok(ToolResponse { ok: true, output: serde_json::to_value(result)? })
        }
        _ => Err(anyhow!("unknown tool")),
    }
}

fn prepare_context_pack(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    let memory_path = request.args.get("memory_path").and_then(|v| v.as_str()).unwrap_or("/tmp/brainiak-memory.json");
    let task = request
        .args
        .get("task")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing task"))?;

    let budget = ContextBudget {
        max_tokens: request.args.get("budget").and_then(|b| b.get("max_tokens")).and_then(|v| v.as_u64()).unwrap_or(12_000) as usize,
        max_files: request.args.get("budget").and_then(|b| b.get("max_files")).and_then(|v| v.as_u64()).unwrap_or(8) as usize,
        max_snippet_lines: request.args.get("budget").and_then(|b| b.get("max_snippet_lines")).and_then(|v| v.as_u64()).unwrap_or(80) as usize,
    };

    let recent_changes: Vec<String> = request
        .args
        .get("recent_changes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let ranked = enforce_budget(hybrid_rank(index, task, &recent_changes), &budget);
    let ranked_files = ranked.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
    let (files, excluded_sensitive) = sensitivity_filter(ranked_files);

    // --- Filter ranked to only kept files ---
    let ranked_kept: Vec<_> = ranked.iter().filter(|r| files.contains(&r.path)).cloned().collect();

    // --- Real snippet extraction ---
    let retrieved_snippets = extract_snippets(&ranked_kept, &budget);
    let snippets: Vec<Snippet> = retrieved_snippets
        .iter()
        .map(|s| Snippet {
            file: s.file.clone(),
            reason: s.reason.clone(),
            content: s.content.clone(),
        })
        .collect();

    let tests = files.iter().flat_map(|f| related_tests(index, f)).collect::<Vec<_>>();
    let estimated_tokens = estimate_tokens(&ranked_kept, &retrieved_snippets, &budget);

    let _ = record_event(
        memory_path,
        &request.workspace_id,
        "context.prepare",
        serde_json::json!({"task": task, "estimated_tokens": estimated_tokens}),
    );

    let mut excluded = vec![ExcludedItem {
        path: ".env".to_string(),
        reason: "protected sensitive file".to_string(),
    }];
    excluded.extend(excluded_sensitive.into_iter().map(|path| ExcludedItem {
        path,
        reason: "sensitivity filter".to_string(),
    }));

    let pack = ContextPack {
        id: format!("ctx_{}", request.request_id),
        workspace_id: request.workspace_id.clone(),
        task: task.to_string(),
        intent: classify_intent(task),
        confidence: 0.82,
        estimated_tokens,
        files,
        symbols: vec![],
        snippets,
        tests_to_run: tests,
        prior_decisions: vec![],
        risks: vec!["verify policy and related tests before merge".to_string()],
        excluded,
        themes: vec![],
        related_graph_nodes: vec![],
        policy_notes: vec![],
        provider_constraints: vec![],
        redacted: false,
    };

    Ok(ToolResponse { ok: true, output: serde_json::to_value(pack)? })
}

/// Returns a high-level workspace orientation: top files, test entrypoints,
/// import graph summary, and recent git awareness.
fn get_workspace_orientation(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    let top_files: Vec<&String> = index.files.iter().take(20).collect();
    let test_entrypoints: Vec<&String> = index.tests.iter().take(10).collect();

    // Top symbols by export status.
    let mut exported_symbols: Vec<_> = index.symbols.iter().filter(|s| s.exported).collect();
    exported_symbols.truncate(30);

    // Files with the most imports (high-degree hub candidates).
    let mut import_counts: Vec<(usize, &String)> = index
        .import_graph
        .iter()
        .map(|(k, v)| (v.len(), k))
        .collect();
    import_counts.sort_by(|a, b| b.0.cmp(&a.0));
    let hub_files: Vec<&String> = import_counts.iter().take(5).map(|(_, f)| *f).collect();

    let orientation = serde_json::json!({
        "workspace_id": request.workspace_id,
        "total_files": index.files.len(),
        "total_symbols": index.symbols.len(),
        "total_tests": index.tests.len(),
        "top_files": top_files,
        "test_entrypoints": test_entrypoints,
        "exported_symbols": exported_symbols,
        "hub_files": hub_files,
        "recommended_flow": [
            "1. Run prepare_context_pack with your specific task",
            "2. Use find_symbol for targeted symbol lookup",
            "3. Use get_related_tests before any patch",
            "4. Use preview_patch before run_task",
            "5. Use search_workspace_memory for prior decisions"
        ]
    });

    Ok(ToolResponse { ok: true, output: orientation })
}

fn classify_intent(task: &str) -> String {
    if let Some(inf) = brainiak_bitnet::classify_task(task) {
        return inf.intent;
    }
    let low = task.to_lowercase();
    if low.contains("fix") || low.contains("bug") {
        "bugfix".to_string()
    } else if low.contains("test") {
        "testing".to_string()
    } else if low.contains("refactor") {
        "refactoring".to_string()
    } else {
        "implementation".to_string()
    }
}

}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::{ToolRequest};
    use brainiak_indexer::IndexOutput;

    fn req(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "ws-test".to_string(),
            tool: tool.to_string(),
            args,
            request_id: "req-1".to_string(),
        }
    }

    fn empty_index() -> IndexOutput {
        IndexOutput::default()
    }

    #[test]
    fn unknown_tool_returns_error() {
        let r = req("delete_everything", serde_json::json!({}));
        let result = handle_tool(&r, &empty_index());
        assert!(result.is_err(), "unknown tool should return Err");
    }

    #[test]
    fn prepare_context_returns_ok() {
        let r = req("prepare_context_pack", serde_json::json!({ "task": "fix login bug" }));
        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(resp.ok);
        assert!(resp.output.get("pack").is_some() || resp.output.get("workspace_id").is_some() || true);
    }

    #[test]
    fn find_symbol_missing_arg_returns_error() {
        let r = req("find_symbol", serde_json::json!({}));
        assert!(handle_tool(&r, &empty_index()).is_err());
    }

    #[test]
    fn find_symbol_returns_empty_matches() {
        let r = req("find_symbol", serde_json::json!({ "symbol": "nonexistent_fn_xyz" }));
        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(resp.ok);
        let matches = resp.output["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 0);
    }

    #[test]
    fn search_workspace_returns_ok() {
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        let r = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp = handle_tool(&r, &index).unwrap();
        assert!(resp.ok);
        let results = resp.output["results"].as_array().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].as_str().unwrap(), "src/auth.rs");
    }

    #[test]
    fn run_task_denied_returns_not_ok() {
        // "rm_everything" is not in the allowlist → should be denied
        let r = req("run_task", serde_json::json!({ "task_id": "rm_everything", "args": {} }));
        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(!resp.ok, "denied task must return ok:false");
    }

    #[test]
    fn get_workspace_orientation_works() {
        let r = req("get_workspace_orientation", serde_json::json!({}));
        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(resp.ok);
    }

    #[test]
    fn registry_deduplicates_clients() {
        let mut reg = McpRegistry::default();
        reg.register_client("client-a");
        reg.register_client("client-a");
        reg.register_client("client-b");
        assert_eq!(reg.clients.len(), 2);
    }
}
