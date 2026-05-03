use anyhow::{Result, anyhow};
use brainiak_core::{ContextPack, ExcludedItem, Snippet, ToolRequest, ToolResponse};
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
