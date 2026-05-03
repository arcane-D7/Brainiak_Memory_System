use anyhow::{Result, anyhow};
use brainiak_audit::append_event;
use brainiak_core::{ContextPack, ExcludedItem, Snippet, ToolRequest, ToolResponse};
use brainiak_memory::{record_event, search_global_knowledge, search_workspace_memory};
use brainiak_policy::{WorkspacePolicy, evaluate_task};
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
    let task = request
        .args
        .get("task")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing task"))?;

    let files = find_files_by_intent(index, task, 8);
    let tests = files
        .iter()
        .flat_map(|f| related_tests(index, f))
        .collect::<Vec<_>>();

    let snippets = files
        .iter()
        .take(2)
        .map(|f| Snippet {
            file: f.clone(),
            reason: "intent match".to_string(),
            content: "snippet omitted in v0".to_string(),
        })
        .collect::<Vec<_>>();

    let pack = ContextPack {
        id: format!("ctx_{}", request.request_id),
        workspace_id: request.workspace_id.clone(),
        task: task.to_string(),
        intent: classify_intent(task),
        confidence: 0.75,
        estimated_tokens: (files.len() * 800).max(800),
        files,
        symbols: vec![],
        snippets,
        tests_to_run: tests,
        prior_decisions: vec![],
        risks: vec!["validate policy before command execution".to_string()],
        excluded: vec![ExcludedItem {
            path: ".env".to_string(),
            reason: "protected sensitive file".to_string(),
        }],
    };

    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(pack)?,
    })
}

fn classify_intent(task: &str) -> String {
    let low = task.to_lowercase();
    if low.contains("fix") || low.contains("bug") {
        "bugfix".to_string()
    } else if low.contains("test") {
        "testing".to_string()
    } else {
        "implementation".to_string()
    }
}
