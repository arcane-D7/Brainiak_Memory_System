use anyhow::{Result, anyhow};
use brainiak_core::{
    ContextPack, DelegationHint, DelegationStatus, ExcludedItem, PiiMatch, Snippet, ToolRequest,
    ToolResponse,
};
use brainiak_indexer::IndexOutput;
use brainiak_memory::hybrid_search_episodes;
use brainiak_retrieval::{
    ContextBudget, RankedFile, embedding_rank, enforce_budget_with_greedy_drop, estimate_tokens,
    extract_snippets, hybrid_rank, reciprocal_rank_fusion, scan_content_for_pii,
    sensitivity_filter,
};
use std::collections::HashMap;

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

    // --- Try embedding query early (used for both file ranking and memory search) ---
    let embedding_policy = request
        .args
        .get("embedding_fallback_policy")
        .and_then(|value| value.as_str());
    let allow_model_download = request
        .args
        .get("allow_model_download")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let embedding_attempt = crate::utils::try_embed_query_with_policy(
        db_path,
        task,
        embedding_policy,
        allow_model_download,
    )
    .await;
    let query_emb: Option<Vec<f32>> = embedding_attempt
        .as_ref()
        .and_then(|attempt| attempt.embedding.clone());
    let embeddings_available = query_emb.is_some();

    // --- BM25 + symbol + git ranking (always works) ---
    let bm25_ranked = hybrid_rank(index, task, &recent_changes);

    // --- Embedding-based ranking + RRF fusion (when embeddings available) ---
    let ranked = if let Some(ref emb) = query_emb {
        let emb_ranked = embedding_rank(emb, &index.file_embeddings);
        let bm25_pairs: Vec<(String, f64)> = bm25_ranked
            .iter()
            .map(|r| (r.path.clone(), r.score as f64))
            .collect();
        let fused = reciprocal_rank_fusion(&[bm25_pairs, emb_ranked], 60);
        let bm25_map: HashMap<&str, &RankedFile> =
            bm25_ranked.iter().map(|r| (r.path.as_str(), r)).collect();
        fused
            .into_iter()
            .map(|(path, score)| {
                let mut reasons = bm25_map
                    .get(path.as_str())
                    .map(|r| r.reasons.clone())
                    .unwrap_or_default();
                reasons.push("rrf_fused".to_string());
                RankedFile {
                    path,
                    score: score as f32,
                    reasons,
                }
            })
            .collect()
    } else {
        bm25_ranked
    };

    // --- Import graph 1-hop expansion: when BM25 finds seed files, also
    //     include files they directly import. ---
    let seed_paths: Vec<String> = ranked.iter().map(|r| r.path.clone()).collect();
    let mut expanded: Vec<RankedFile> = Vec::new();
    for seed in &seed_paths {
        if let Some(imports) = index.import_graph.get(seed) {
            for imported in imports {
                if !seed_paths.contains(imported) && !expanded.iter().any(|e| e.path == *imported) {
                    expanded.push(RankedFile {
                        path: imported.clone(),
                        score: 0.1,
                        reasons: vec!["import_graph_1hop".to_string()],
                    });
                }
            }
        }
    }
    let ranked: Vec<RankedFile> = ranked.into_iter().chain(expanded).collect();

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
        if let Some(ref redacted) = scan.redacted_content {
            let found_pii = scan.found_pii.clone();
            pii_scan_results.extend(found_pii.clone());
            let content = apply_pii_overrides(
                db_path,
                &request.workspace_id,
                &s.file,
                found_pii,
                redacted,
                &s.content,
            );
            snippets.push(Snippet {
                file: s.file.clone(),
                reason: s.reason.clone(),
                content,
            });
        } else {
            snippets.push(Snippet {
                file: s.file.clone(),
                reason: s.reason.clone(),
                content: s.content.clone(),
            });
        }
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
        serde_json::json!({ "task": task, "estimated_tokens": estimated_tokens }),
        "internal",
    ) {
        eprintln!("audit WARN: failed to record context.prepare: {}", e);
    }

    // --- Enrich with memory hits (prior decisions) using optional embedding re-ranking ---
    // query_emb already computed above — reuse it.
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
    let (related_graph_nodes, storage_themes): (Vec<String>, Vec<String>) =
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

    // --- QT-6101: Extract themes from task + ranked file content using TF-IDF ---
    let extracted_themes = extract_themes_tfidf(task, &ranked_kept, &storage_themes);
    let themes = if extracted_themes.is_empty() {
        storage_themes
    } else {
        extracted_themes
    };

    // Confidence: weighted by embedding availability and fraction of scored files.
    // When embeddings are available, confidence is boosted by 0.15.
    let confidence = if ranked_kept.is_empty() {
        0.0_f32
    } else {
        let scored = ranked_kept.iter().filter(|r| r.score > 0.0).count();
        let base = (scored as f32 / ranked_kept.len() as f32).clamp(0.05, 0.9);
        if embeddings_available {
            (base + 0.15).min(1.0)
        } else {
            base
        }
    };

    // Build delegation hint for the calling agent.
    let delegation = {
        let emb_status = if embeddings_available {
            "with embeddings"
        } else {
            "BM25-only"
        };
        if confidence > 0.7 && embeddings_available {
            Some(DelegationHint {
                status: DelegationStatus::Complete,
                reason: Some(format!(
                    "High-confidence context pack ({emb_status}, confidence={confidence:.2}). Ready for direct use."
                )),
                instructions_for_agent: None,
                suggested_next_actions: vec![
                    "Call find_symbol for targeted symbol lookup".to_string(),
                    "Call get_related_tests to find test files".to_string(),
                ],
            })
        } else if confidence > 0.3 {
            Some(DelegationHint {
                status: DelegationStatus::Partial,
                reason: Some(format!(
                    "Moderate confidence context pack ({emb_status}, confidence={confidence:.2}). Review before use."
                )),
                instructions_for_agent: Some(
                    "The context pack was built with moderate confidence. Review the snippets and verify they're relevant to the task before using them as context for code generation.".to_string()
                ),
                suggested_next_actions: vec![
                    "Use find_symbol for targeted symbol lookup".to_string(),
                    "Use get_related_tests to find test files".to_string(),
                    "Verify snippets are relevant to the task".to_string(),
                ],
            })
        } else {
            Some(DelegationHint {
                status: DelegationStatus::NeedsAgentReranking,
                reason: Some(format!(
                    "Low-confidence context pack ({emb_status}, confidence={confidence:.2}). BM25-only ranking applied."
                )),
                instructions_for_agent: Some(
                    "BM25-only ranking applied. Consider reranking these candidates with your LLM or calling find_symbol for targeted lookup."
                        .to_string(),
                ),
                suggested_next_actions: vec![
                    "Rerank candidates with your LLM for better relevance".to_string(),
                    "Call find_symbol with specific symbol names from the task".to_string(),
                    "Call get_related_tests for test file discovery".to_string(),
                    "Call search_workspace_memory for prior decisions".to_string(),
                ],
            })
        }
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
        delegation,
    };

    let mut output = serde_json::to_value(pack)?;
    if let Some(object) = output.as_object_mut() {
        object.insert(
            "embedding".to_string(),
            serde_json::to_value(embedding_attempt)?,
        );
    }
    Ok(ToolResponse { ok: true, output })
}

// ---------------------------------------------------------------------------
// QT-6101: Theme extraction via TF-IDF keyword analysis
// ---------------------------------------------------------------------------

/// Extract themes (keywords) from the task string and ranked file paths
/// using a simplified TF-IDF approach.
///
/// Returns 3-5 keywords that best represent the task context.
fn extract_themes_tfidf(
    task: &str,
    ranked_files: &[RankedFile],
    storage_themes: &[String],
) -> Vec<String> {
    // Tokenize the task
    let stop_words: std::collections::HashSet<&str> = [
        "the", "a", "an", "to", "in", "on", "at", "for", "of", "with", "and", "or", "not", "is",
        "are", "was", "were", "be", "been", "being", "have", "has", "had", "do", "does", "did",
        "will", "would", "could", "should", "may", "might", "must", "can", "this", "that", "these",
        "those", "it", "its", "as", "by", "from", "up", "down", "out", "if", "then", "else",
        "when", "where", "why", "how", "all", "any", "both", "each", "few", "more", "most",
        "other", "some", "such", "no", "nor", "only", "own", "same", "so", "than", "too", "very",
        "just", "into", "about", "but", "fix", "add", "update", "remove", "change", "make", "get",
        "set", "use", "using", "new", "old",
    ]
    .into_iter()
    .collect();

    // Build document frequency map from file paths
    let mut doc_freq: HashMap<String, usize> = HashMap::new();
    let mut total_docs = 0usize;

    // Each file path is a "document"
    for rf in ranked_files {
        let tokens = tokenize_path(&rf.path);
        if tokens.is_empty() {
            continue;
        }
        total_docs += 1;
        let seen: std::collections::HashSet<&str> = tokens.iter().map(|s| s.as_str()).collect();
        for token in seen {
            *doc_freq.entry(token.to_string()).or_default() += 1;
        }
    }

    // Also tokenize the task itself
    let task_tokens: Vec<String> = task
        .split_whitespace()
        .filter(|w| {
            let lower = w.to_lowercase();
            lower.len() > 2 && !stop_words.contains(lower.as_str())
        })
        .map(|w| w.to_lowercase())
        .collect();

    // Compute TF-IDF scores for task tokens
    let mut scores: HashMap<String, f64> = HashMap::new();
    for token in &task_tokens {
        let tf = task_tokens.iter().filter(|t| **t == *token).count() as f64;
        let df = doc_freq.get(token).copied().unwrap_or(0) as f64;
        // IDF: log(1 + total_docs / (1 + df)) — smoothed
        let idf = if total_docs > 0 {
            (1.0 + total_docs as f64 / (1.0 + df)).ln()
        } else {
            1.0
        };
        let score = tf * idf;
        *scores.entry(token.clone()).or_default() += score;
    }

    // Also score tokens from file paths that match task tokens
    for rf in ranked_files {
        let path_tokens = tokenize_path(&rf.path);
        for pt in &path_tokens {
            if task_tokens.contains(pt) {
                let df = doc_freq.get(pt).copied().unwrap_or(1) as f64;
                let idf = (1.0 + total_docs as f64 / (1.0 + df)).ln();
                *scores.entry(pt.clone()).or_default() += idf * 0.5;
            }
        }
    }

    // Sort by score descending, take top 5
    let mut sorted: Vec<(String, f64)> = scores.into_iter().collect();
    sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut themes: Vec<String> = sorted.into_iter().take(5).map(|(k, _)| k).collect();

    // Merge with storage themes if we have room
    if themes.len() < 3 {
        for st in storage_themes {
            if !themes.contains(st) {
                themes.push(st.clone());
                if themes.len() >= 5 {
                    break;
                }
            }
        }
    }

    themes
}

/// Tokenize a file path into meaningful keywords.
fn tokenize_path(path: &str) -> Vec<String> {
    path.split(['/', '\\', '_', '-', '.'])
        .filter(|s| {
            let lower = s.to_lowercase();
            lower.len() > 2
                && lower != "rs"
                && lower != "ts"
                && lower != "tsx"
                && lower != "js"
                && lower != "jsx"
                && lower != "src"
                && lower != "lib"
                && lower != "test"
                && lower != "tests"
                && lower != "mod"
                && lower != "main"
        })
        .map(|s| s.to_lowercase())
        .collect()
}

// ---------------------------------------------------------------------------
// Helper: detect project name from manifest files in the workspace root
// ---------------------------------------------------------------------------

fn detect_project_id_from_manifest(workspace_root: &std::path::Path) -> Option<String> {
    // Check Cargo.toml for [package].name
    let cargo_toml = workspace_root.join("Cargo.toml");
    if cargo_toml.is_file()
        && let Ok(content) = std::fs::read_to_string(&cargo_toml)
    {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(stripped) = trimmed.strip_prefix("name = ") {
                let name = stripped.trim().trim_matches('"');
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }

    // Check package.json
    let package_json = workspace_root.join("package.json");
    if package_json.is_file()
        && let Ok(content) = std::fs::read_to_string(&package_json)
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&content)
        && let Some(name) = json["name"].as_str()
    {
        return Some(name.to_string());
    }

    // Fallback: directory name
    workspace_root
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
}

// ---------------------------------------------------------------------------
// Helper: find hub files (most imported by other files in the graph)
// ---------------------------------------------------------------------------

fn calculate_hub_files(index: &IndexOutput, top_n: usize) -> Vec<serde_json::Value> {
    let mut import_counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for imports in index.import_graph.values() {
        for imported in imports {
            *import_counts.entry(imported.as_str()).or_default() += 1;
        }
    }

    let mut sorted: Vec<_> = import_counts.into_iter().collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.1));

    sorted
        .into_iter()
        .take(top_n)
        .map(|(path, count)| serde_json::json!({ "path": path, "import_count": count }))
        .collect()
}

// ---------------------------------------------------------------------------
// Helper: find top files (most symbols defined)
// ---------------------------------------------------------------------------

/// Applies persisted PII redaction overrides (UX-2801) to a snippet.
///
/// `redacted` has every detected PII value replaced with `[REDACTED_PII]`.
/// For each override row matching `(workspace_id, file, pii_type)` the
/// approved match values are restored; all other PII stays redacted.
///
/// Rebuilds the snippet from the original content, redacting only the
/// matches not covered by an override, so restored values never collide
/// with remaining redactions.
fn apply_pii_overrides(
    db_path: &str,
    workspace_id: &str,
    file: &str,
    found_pii: Vec<brainiak_core::PiiMatch>,
    redacted: &str,
    original: &str,
) -> String {
    let storage = match brainiak_storage::Storage::open(db_path) {
        Ok(s) => s,
        Err(_) => return redacted.to_string(),
    };
    let overrides = storage.list_pii_overrides(workspace_id).unwrap_or_default();
    if overrides.is_empty() {
        return redacted.to_string();
    }
    // Path comparison must be separator-agnostic: overrides may be stored
    // with forward slashes while the index reports OS-native separators
    // (Windows backslashes), and vice versa.
    let normalize = |p: &str| p.replace('\\', "/");
    let approved_kinds: std::collections::HashSet<&str> = overrides
        .iter()
        .filter(|row| normalize(&row.file) == normalize(file))
        .map(|row| row.pii_type.as_str())
        .collect();
    if approved_kinds.is_empty() {
        return redacted.to_string();
    }
    // Start from the original text and redact only matches that are NOT
    // covered by an override in this file.
    let mut content = original.to_string();
    for m in &found_pii {
        if !approved_kinds.contains(m.kind.as_str()) {
            content = content.replace(&m.matched, "[REDACTED_PII]");
        }
    }
    content
}

fn calculate_top_files(index: &IndexOutput, top_n: usize) -> Vec<serde_json::Value> {
    let mut symbol_counts: std::collections::HashMap<&str, usize> =
        std::collections::HashMap::new();
    for sym in &index.symbols {
        *symbol_counts.entry(sym.file.as_str()).or_default() += 1;
    }

    let mut sorted: Vec<_> = symbol_counts.into_iter().collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.1));

    sorted
        .into_iter()
        .take(top_n)
        .map(|(path, count)| serde_json::json!({ "path": path, "symbol_count": count }))
        .collect()
}

/// Returns a high-level workspace orientation: top files, test entrypoints,
/// import graph summary, project context, and recent git awareness.
pub fn get_workspace_orientation(
    request: &ToolRequest,
    index: &IndexOutput,
) -> Result<ToolResponse> {
    let test_entrypoints: Vec<&String> = index.tests.iter().take(10).collect();

    // Top symbols by export status.
    let mut exported_symbols: Vec<_> = index.symbols.iter().filter(|s| s.exported).collect();
    exported_symbols.truncate(30);

    // ── Structured top/hub files ────────────────────────────────────────
    let top_files = calculate_top_files(index, 20);
    let hub_files = calculate_hub_files(index, 10);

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

    // ── Fallback: detect project_id from manifest files ─────────────────
    let manifest_project_id = if detected_project_id.is_none() {
        (|| -> Option<String> {
            let storage = brainiak_storage::Storage::open(&db_path).ok()?;
            let ws = storage.get_workspace(&request.workspace_id).ok()??;
            let root = std::path::Path::new(ws.roots.first()?);
            detect_project_id_from_manifest(root)
        })()
    } else {
        None
    };
    let final_project_id = detected_project_id.or(manifest_project_id);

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
        "project_id": final_project_id,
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

    // UX-2801: overrides restore approved PII values on the next pack.
    #[tokio::test]
    async fn pii_override_restores_approved_value_in_next_pack() {
        use brainiak_storage::PiiOverride;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src/app")).unwrap();
        std::fs::write(
            root.join("src/app/main.py"),
            "EMAIL=admin@example.com  TOKEN=sk-testkey1234567890abcdef\nprint(\"hi\")\n",
        )
        .unwrap();

        // Same database the pipeline tool reads via Storage::open.
        let db = root.join("test.db");
        let db_path = db.to_str().unwrap();
        let storage = brainiak_storage::Storage::open(db_path).unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        // The index stores absolute paths; the override must reference the
        // same absolute file path that pii_scan_results reports.
        let abs_file = root.join("src/app/main.py").to_string_lossy().to_string();
        storage
            .add_pii_override(&PiiOverride {
                id: "ov-1".to_string(),
                workspace_id: "ws-pii".to_string(),
                file: abs_file.clone(),
                line: 1,
                pii_type: "email".to_string(),
                created_at: now,
                created_by: "user".to_string(),
            })
            .unwrap();

        let index = brainiak_indexer::build_index(&[root.to_str().unwrap().to_string()])
            .expect("index build");

        let request = ToolRequest {
            workspace_id: "ws-pii".to_string(),
            project_id: None,
            tool: "prepare_context_pack".to_string(),
            args: serde_json::json!({
                "task": "update main app config",
                "files": ["src/app/main.py"],
                "db_path": db_path,
                "budget": { "max_files": 4, "max_tokens": 4000, "max_snippet_lines": 40 }
            }),
            request_id: "req-pii".to_string(),
        };
        let resp = prepare_context_pack(&request, &index, None, db_path)
            .await
            .unwrap();
        let pack = resp.output.as_object().expect("json object");
        let snippets = pack
            .get("snippets")
            .and_then(|v| v.as_array())
            .expect("snippets array");
        let joined: String = snippets
            .iter()
            .filter_map(|s| s.get("content").and_then(|v| v.as_str()))
            .collect();
        assert!(
            joined.contains("admin@example.com"),
            "email with an override must keep its original value: {joined}"
        );
        assert!(
            joined.contains("[REDACTED_PII]"),
            "non-overridden PII must stay redacted: {joined}"
        );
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
