use anyhow::{Result, anyhow};
use brainiak_core::{ContextPack, ExcludedItem, PiiMatch, Snippet, ToolRequest, ToolResponse};
use brainiak_indexer::IndexOutput;
use brainiak_memory::hybrid_search_episodes;
use brainiak_retrieval::{
    ContextBudget, enforce_budget_with_greedy_drop, estimate_tokens, extract_snippets, hybrid_rank,
    scan_content_for_pii, sensitivity_filter,
};

/// Lightweight search for existing similar events (count only).
#[allow(dead_code)]
pub(crate) fn storage_small_search(
    db_path: &str,
    workspace_id: &str,
    query: &str,
) -> Result<usize> {
    let storage = brainiak_storage::Storage::open(db_path)?;
    let events = storage.search_event_memory(workspace_id, Some(query), None, None, 3)?;
    Ok(events.len())
}

/// Classify the intent of a task string.
pub fn classify_intent(task: &str) -> String {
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

/// Prepares a ranked context pack for a coding task by extracting the most
/// relevant snippets from the workspace index.
pub async fn prepare_context_pack(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let task = request
        .args
        .get("task")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing task"))?;

    let budget = ContextBudget {
        max_tokens: request
            .args
            .get("budget")
            .and_then(|b| b.get("max_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(12_000) as usize,
        max_files: request
            .args
            .get("budget")
            .and_then(|b| b.get("max_files"))
            .and_then(|v| v.as_u64())
            .unwrap_or(8) as usize,
        max_snippet_lines: request
            .args
            .get("budget")
            .and_then(|b| b.get("max_snippet_lines"))
            .and_then(|v| v.as_u64())
            .unwrap_or(80) as usize,
    };

    let recent_changes: Vec<String> = request
        .args
        .get("recent_changes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let ranked = hybrid_rank(index, task, &recent_changes);

    // --- Project-scoped filtering: keep only files under project root ---
    let root_prefix =
        resolved_project_id.and_then(|pid| crate::utils::project_root_prefix(db_path, pid));
    let ranked: Vec<_> = ranked
        .into_iter()
        .filter(|r| root_prefix.as_ref().is_none_or(|rp| r.path.starts_with(rp)))
        .collect();

    // --- Hard token budget enforcement with greedy drop ---
    let budget_result = enforce_budget_with_greedy_drop(ranked, &budget);
    let ranked = budget_result.files;

    let ranked_files = ranked.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
    let (files, excluded_sensitive) = sensitivity_filter(ranked_files);

    // --- Filter ranked to only kept files ---
    let ranked_kept: Vec<_> = ranked
        .iter()
        .filter(|r| files.contains(&r.path))
        .cloned()
        .collect();

    // --- Real snippet extraction ---
    let retrieved_snippets = extract_snippets(&ranked_kept, &budget);

    // --- Content-level PII scan on extracted snippets ---
    let mut pii_scan_results: Vec<PiiMatch> = Vec::new();
    let mut snippets: Vec<Snippet> = Vec::new();
    for s in &retrieved_snippets {
        let scan = scan_content_for_pii(&s.content);
        let content = if let Some(ref redacted) = scan.redacted_content {
            pii_scan_results.extend(scan.found_pii);
            redacted.clone()
        } else {
            s.content.clone()
        };
        snippets.push(Snippet {
            file: s.file.clone(),
            reason: s.reason.clone(),
            content,
        });
    }

    let tests = files
        .iter()
        .flat_map(|f| brainiak_indexer::related_tests(index, f))
        .collect::<Vec<_>>();
    let estimated_tokens = estimate_tokens(&ranked_kept, &retrieved_snippets, &budget);

    // --- db_path must be resolved before any SQLite calls ---
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(crate::utils::default_db_path);

    if let Err(e) = brainiak_memory::record_event_db(
        &db_path,
        &request.workspace_id,
        None,
        "context.prepare",
        "mcp",
        serde_json::json!({"task": task, "estimated_tokens": estimated_tokens}),
        "internal",
    ) {
        eprintln!("audit WARN: failed to record context.prepare: {}", e);
    }

    // --- Enrich with memory hits (prior decisions) using optional embedding re-ranking ---
    let query_emb: Option<Vec<f32>> = crate::utils::try_embed_query(&db_path, task).await;
    let prior_decisions: Vec<String> = hybrid_search_episodes(
        &db_path,
        &request.workspace_id,
        task,
        query_emb.as_deref(),
        5,
    )
    .unwrap_or_default()
    .into_iter()
    .map(|se| {
        format!(
            "[{}] {}: {}",
            se.match_kind, se.episode.title, se.episode.summary
        )
    })
    .collect();

    // --- Symbols matching task terms (from index) ---
    let task_lower = task.to_lowercase();
    let symbols: Vec<String> = index
        .symbols
        .iter()
        .filter(|s| {
            files.contains(&s.file)
                || s.name
                    .to_lowercase()
                    .contains(task_lower.split_whitespace().next().unwrap_or(""))
        })
        .take(20)
        .map(|s| format!("{}::{} ({}:{})", s.file, s.name, s.kind, s.line))
        .collect();

    // --- Related graph nodes and themes from storage (single connection) ---
    let (related_graph_nodes, themes): (Vec<String>, Vec<String>) =
        (|| -> anyhow::Result<(Vec<String>, Vec<String>)> {
            let storage = brainiak_storage::Storage::open(&db_path)?;

            // Related graph nodes
            let nodes = storage.query_graph_nodes(&request.workspace_id, None)?;
            let task_tokens: Vec<String> =
                task.split_whitespace().map(|t| t.to_lowercase()).collect();
            let related_graph_nodes: Vec<String> = nodes
                .into_iter()
                .filter(|n| {
                    let label_low = n.label.to_lowercase();
                    let path_low = n.path.as_deref().unwrap_or("").to_lowercase();
                    task_tokens
                        .iter()
                        .any(|t| label_low.contains(t.as_str()) || path_low.contains(t.as_str()))
                })
                .take(10)
                .map(|n| n.id)
                .collect();

            // Themes
            let theme_nodes = storage.query_graph_nodes(&request.workspace_id, Some("theme"))?;
            let themes: Vec<String> = theme_nodes.into_iter().map(|n| n.label).collect();

            Ok((related_graph_nodes, themes))
        })()
        .unwrap_or_default();

    // Confidence: weight by fraction of files that had positive BM25 score
    let confidence = if ranked_kept.is_empty() {
        0.0_f32
    } else {
        let scored = ranked_kept.iter().filter(|r| r.score > 0.0).count();
        (scored as f32 / ranked_kept.len() as f32).clamp(0.1, 1.0)
    };

    // --- Policy notes and provider constraints ---
    let policy = crate::utils::load_workspace_policy_from_storage(&db_path, &request.workspace_id);
    let mut policy_notes: Vec<String> = Vec::new();
    if policy.deny_all_remote_providers {
        policy_notes.push("Remote providers are disabled for this workspace.".to_string());
    }
    if policy.require_context_preview {
        policy_notes.push("Context preview required before sending to remote models.".to_string());
    }
    if !policy.approved_model_providers.is_empty() {
        policy_notes.push(format!(
            "Approved providers: {}",
            policy.approved_model_providers.join(", ")
        ));
    }
    if !policy.tool_denylist.is_empty() {
        policy_notes.push(format!("Denied tools: {}", policy.tool_denylist.join(", ")));
    }
    let provider_constraints: Vec<String> = if policy.deny_all_remote_providers {
        vec!["offline_only".to_string()]
    } else {
        policy.approved_model_providers.clone()
    };

    let mut excluded = vec![ExcludedItem {
        path: ".env".to_string(),
        reason: "protected sensitive file".to_string(),
    }];
    excluded.extend(excluded_sensitive.iter().cloned().map(|path| ExcludedItem {
        path,
        reason: "sensitivity filter".to_string(),
    }));

    // Automatic redaction: true when sensitive content was excluded or
    // the task itself references secrets/credentials.
    let redacted = !excluded_sensitive.is_empty() || {
        let low = task.to_lowercase();
        low.contains("secret")
            || low.contains("password")
            || low.contains("token")
            || low.contains("credential")
            || low.contains("api key")
            || low.contains("private key")
    };

    let pack = ContextPack {
        id: format!("ctx_{}", request.request_id),
        workspace_id: request.workspace_id.clone(),
        project_id: resolved_project_id.map(|s| s.to_string()),
        task: task.to_string(),
        intent: classify_intent(task),
        confidence,
        estimated_tokens,
        files: files.clone(),
        display_paths: crate::utils::make_display_paths(&db_path, resolved_project_id, &files),
        symbols,
        snippets,
        tests_to_run: tests,
        prior_decisions,
        risks: vec!["verify policy and related tests before merge".to_string()],
        excluded,
        themes,
        related_graph_nodes,
        policy_notes,
        provider_constraints,
        redacted,
        pii_scan_results,
        budget_enforced: budget_result.budget_enforced,
        tokens_dropped: budget_result.tokens_dropped,
        effective_budget: budget_result.effective_budget,
    };

    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(pack)?,
    })
}

/// Returns a high-level workspace orientation: top files, test entrypoints,
/// import graph summary, project context, and recent git awareness.
pub fn get_workspace_orientation(
    request: &ToolRequest,
    index: &IndexOutput,
) -> Result<ToolResponse> {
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
    import_counts.sort_by_key(|k| std::cmp::Reverse(k.0));
    let hub_files: Vec<&String> = import_counts.iter().take(5).map(|(_, f)| *f).collect();

    // ── Project context: detect the current project from CWD ──
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(crate::utils::default_db_path);
    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());
    let detected_project_id = crate::resolve_project_id(
        &db_path,
        &request.workspace_id,
        request.project_id.as_deref(),
        proxy_cwd,
    )
    .ok()
    .flatten();
    let all_projects: Vec<serde_json::Value> = (|| -> Result<_> {
        let s = brainiak_storage::Storage::open(&db_path)?;
        Ok(s.list_projects(&request.workspace_id)?
            .into_iter()
            .map(|p| {
                serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "root_path": p.root_path,
                    "language": p.language_stack_json,
                })
            })
            .collect())
    })()
    .unwrap_or_default();

    let orientation = serde_json::json!({
        "workspace_id": request.workspace_id,
        "project_id": detected_project_id,
        "available_projects": all_projects,
        "total_files": index.files.len(),
        "total_symbols": index.symbols.len(),
        "total_tests": index.tests.len(),
        "top_files": top_files,
        "test_entrypoints": test_entrypoints,
        "exported_symbols": exported_symbols,
        "hub_files": hub_files,
        "index_status": {
            "last_indexed_at": serde_json::Value::Null,
            "stale": false,
            "file_count": index.files.len()
        },
        "recommended_flow": [
            "1. Run prepare_context_pack with your specific task",
            "2. Use find_symbol for targeted symbol lookup",
            "3. Use get_related_tests before any patch",
            "4. Use preview_patch before terminal_run",
            "5. Use search_workspace_memory for prior decisions"
        ]
    });

    Ok(ToolResponse {
        ok: true,
        output: orientation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;
    use brainiak_indexer::IndexOutput;

    fn make_request(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test-workspace".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test-req-id".to_string(),
        }
    }

    #[tokio::test]
    async fn test_prepare_context_pack_missing_task() {
        let request = make_request("prepare_context_pack", serde_json::json!({}));
        let index = IndexOutput::default();
        let result = prepare_context_pack(&request, &index, None, ":memory:").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_prepare_context_pack_empty_index() {
        let request = make_request(
            "prepare_context_pack",
            serde_json::json!({
                "task": "fix login bug",
                "db_path": ":memory:",
            }),
        );
        let index = IndexOutput::default();
        let result = prepare_context_pack(&request, &index, None, ":memory:").await;
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        // With empty index, files should be empty
        let files = response.output["files"].as_array().unwrap();
        assert_eq!(files.len(), 0, "expected no files with empty index");
        // Confidence should be 0 when no files are ranked
        assert_eq!(response.output["confidence"], 0.0);
    }
}

// classify_intent is defined at the top of this file (line ~19)
