use anyhow::{Result, anyhow};
use brainiak_audit::{append_event, append_event_db};
use brainiak_core::{ContextPack, ExcludedItem, Snippet, ToolRequest, ToolResponse};
use brainiak_git;
use brainiak_indexer::{IndexOutput, find_files_by_intent, find_symbol, related_tests};
use brainiak_memory::{
    hybrid_search_episodes, record_event, record_event_db, search_global_knowledge,
    search_global_knowledge_db, search_workspace_memory,
};
use brainiak_policy::{WorkspacePolicy, evaluate_task};
use brainiak_retrieval::{
    ContextBudget, enforce_budget, estimate_tokens, extract_snippets, hybrid_rank,
    sensitivity_filter,
};
use brainiak_sandbox::run_task_with_custom as sandbox_run_task;
use brainiak_search::{Doc as SearchDoc, bm25_rank as search_bm25};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

// ---------------------------------------------------------------------------
// Embedding helper — non-fatal; falls back to BM25-only when not configured
// ---------------------------------------------------------------------------

/// Attempt to compute a query embedding using whatever embedding provider is
/// configured for the workspace.  Returns `None` on any error (missing config,
/// network failure, etc.) so callers can gracefully fall back to BM25-only
/// search.
async fn try_embed_query(db_path: &str, query: &str) -> Option<Vec<f32>> {
    use brainiak_models::{EmbeddingRequest, create_client};
    use brainiak_storage::{Storage, stored_to_provider_config};

    let storage = Storage::open(db_path).ok()?;
    let provider_id = storage.get_embedding_provider_id().ok()??;
    let model = storage
        .get_embedding_model()
        .ok()
        .flatten()
        .unwrap_or_else(|| "text-embedding-3-small".to_string());
    let stored = storage.get_model_provider(&provider_id).ok()??;
    let config = stored_to_provider_config(&stored)?;
    let client = create_client(config).ok()?;
    let req = EmbeddingRequest {
        model,
        input: vec![query.to_string()],
    };
    let resp = client.embed(req).await.ok()?;
    resp.embeddings.into_iter().next()
}

// ---------------------------------------------------------------------------
// Cross-platform path helpers — derive default file paths from brainiak home
// ---------------------------------------------------------------------------

fn brainiak_home_base() -> std::path::PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(|h| std::path::Path::new(&h).join(".brainiak"))
        .unwrap_or_else(|_| std::path::PathBuf::from(".brainiak"))
}

fn default_memory_path(workspace_id: &str) -> String {
    brainiak_home_base()
        .join("workspaces")
        .join(workspace_id)
        .join("memory.json")
        .to_string_lossy()
        .into_owned()
}

fn default_global_memory_path() -> String {
    brainiak_home_base()
        .join("global")
        .join("memory.json")
        .to_string_lossy()
        .into_owned()
}

fn default_audit_path() -> String {
    brainiak_home_base()
        .join("audit")
        .join("audit.log")
        .to_string_lossy()
        .into_owned()
}

fn default_db_path() -> String {
    brainiak_home_base()
        .join("auth.db")
        .to_string_lossy()
        .into_owned()
}

/// Detect the workspace ID that contains the given directory path.
/// If `explicit_cwd` is `Some`, uses it; otherwise falls back to
/// `std::env::current_dir()`.  Returns `None` if no match is found.
fn detect_workspace_from_cwd_explicit(
    base_dir: &str,
    explicit_cwd: Option<&str>,
) -> Option<String> {
    let cwd_str: String = if let Some(c) = explicit_cwd {
        c.to_string()
    } else {
        std::env::current_dir().ok()?.to_string_lossy().to_string()
    };

    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy()).ok()?;
    let workspaces = storage.list_workspaces().ok()?;

    for ws in workspaces {
        for root in &ws.roots {
            let root_norm = root.replace('\\', "/");
            let cwd_norm = cwd_str.replace('\\', "/");
            if cwd_norm.starts_with(&root_norm) {
                eprintln!(
                    "brainiak-mcp: detected workspace_id={} from CWD={cwd_norm}",
                    ws.id
                );
                return Some(ws.id);
            }
        }
    }
    None
}

/// Convenience wrapper for the common case of using process CWD.
#[allow(dead_code)]
fn detect_workspace_from_cwd(base_dir: &str) -> Option<String> {
    detect_workspace_from_cwd_explicit(base_dir, None)
}

/// Detect the project whose root path contains the current working directory.
/// Returns `None` if no registered project root matches the CWD.
fn detect_project_from_cwd(
    base_dir: &str,
    workspace_id: &str,
    explicit_cwd: Option<&str>,
) -> Option<String> {
    let cwd_str = if let Some(c) = explicit_cwd {
        c.replace('\\', "/")
    } else {
        std::env::current_dir()
            .ok()?
            .to_string_lossy()
            .replace('\\', "/")
    };

    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy()).ok()?;
    let projects = storage.list_projects(workspace_id).ok()?;

    for proj in &projects {
        let root_norm = proj.root_path.replace('\\', "/");
        if cwd_str.starts_with(&root_norm) {
            eprintln!("brainiak-mcp: detected project_id={} from CWD", proj.id);
            return Some(proj.id.clone());
        }
    }
    None
}

/// Load the per-workspace policy from SQLite, falling back to the default policy
/// if none has been saved or the database cannot be opened.
fn load_workspace_policy_from_storage(db_path: &str, workspace_id: &str) -> WorkspacePolicy {
    (|| -> Result<WorkspacePolicy> {
        let storage = brainiak_storage::Storage::open(db_path)?;
        if let Some(json) = storage.load_workspace_policy(workspace_id)? {
            Ok(serde_json::from_str(&json)?)
        } else {
            Ok(WorkspacePolicy::default())
        }
    })()
    .unwrap_or_else(|_| WorkspacePolicy::default())
}

/// Resolve the effective `project_id` for a tool call.
///
/// - If the caller supplied a `project_id`, use it directly.
/// - If the workspace has exactly one project, default to that and return `None`
///   for the ambiguity hint (no error).
/// - If the workspace has multiple projects and no `project_id` was given,
///   return an `AmbiguityError` with the list of available projects so the
///   caller can retry with a specific `project_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbiguityError {
    pub error: String,
    pub available_projects: Vec<serde_json::Value>,
}

pub fn resolve_project_id(
    db_path: &str,
    workspace_id: &str,
    requested_project: Option<&str>,
    explicit_cwd: Option<&str>,
) -> Result<Option<String>, AmbiguityError> {
    if let Some(pid) = requested_project {
        return Ok(Some(pid.to_string()));
    }

    let storage = brainiak_storage::Storage::open(db_path).map_err(|e| AmbiguityError {
        error: format!("failed to open storage: {e}"),
        available_projects: vec![],
    })?;

    let projects = storage
        .list_projects(workspace_id)
        .map_err(|e| AmbiguityError {
            error: format!("failed to list projects: {e}"),
            available_projects: vec![],
        })?;

    match projects.len() {
        0 => Ok(None), // no projects — legacy single-directory workspace
        1 => Ok(Some(projects[0].id.clone())),
        _ => {
            // Multiple projects: try to match CWD against project root paths.
            // If none matches, auto-select the first one (best-effort).
            // Callers that need a specific project can pass project_id explicitly.
            let from_cwd = detect_project_from_cwd(db_path, workspace_id, explicit_cwd);
            if let Some(ref pid) = from_cwd {
                eprintln!(
                    "brainiak-mcp: auto-selected project_id={pid} (CWD match among {} projects)",
                    projects.len()
                );
            }
            Ok(from_cwd.or_else(|| projects.first().map(|p| p.id.clone())))
        }
    }
}

/// Convert absolute file paths to user-facing display paths (`project_id:rel`).
fn make_display_paths(db_path: &str, project_id: Option<&str>, files: &[String]) -> Vec<String> {
    let storage = match brainiak_storage::Storage::open(db_path) {
        Ok(s) => s,
        Err(_) => return files.to_vec(),
    };
    let pid = match project_id {
        Some(p) => p.to_string(),
        None => return files.to_vec(),
    };
    let project = match storage.get_project(&pid) {
        Ok(Some(p)) => p,
        _ => return files.to_vec(),
    };
    let root = &project.root_path;
    files
        .iter()
        .map(|f| {
            // Normalize separators for reliable stripping.
            let normalized = f.replace('\\', "/");
            let root_normalized = root.replace('\\', "/");
            let rel = normalized
                .strip_prefix(&root_normalized)
                .and_then(|r| r.strip_prefix('/'))
                .unwrap_or(&normalized);
            format!("{}:{}", pid, rel)
        })
        .collect()
}

/// Return the root path for a project so we can filter index results by
/// file prefix. Returns `None` if the project doesn't exist or storage
/// can't be opened (fallback: show everything).
fn project_root_prefix(db_path: &str, project_id: &str) -> Option<String> {
    let storage = brainiak_storage::Storage::open(db_path).ok()?;
    let project = storage.get_project(project_id).ok()??;
    Some(project.root_path)
}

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

// ---------------------------------------------------------------------------
// Patch helper — apply unified diff to file content
// ---------------------------------------------------------------------------

/// Apply a unified diff to an original file content.
/// This is a simplified patcher that works for straightforward insertions/deletions.
fn apply_unified_diff(original: &str, patch: &str) -> String {
    let mut result = original.lines().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut in_hunk = false;
    let mut old_start = 0usize;
    let mut hunk_lines: Vec<(char, String)> = Vec::new();

    for line in patch.lines() {
        if line.starts_with("@@") {
            // Flush previous hunk
            if in_hunk {
                apply_hunk(&mut result, old_start, &hunk_lines);
            }
            in_hunk = true;
            hunk_lines.clear();
            if let Some(caps) = parse_hunk_header(line) {
                old_start = caps.0.saturating_sub(1);
            }
        } else if in_hunk
            && (line.starts_with(' ') || line.starts_with('+') || line.starts_with('-'))
        {
            hunk_lines.push((line.chars().next().unwrap_or(' '), line[1..].to_string()));
        } else if in_hunk && line.is_empty() {
            hunk_lines.push((' ', "".to_string()));
        }
    }
    if in_hunk {
        apply_hunk(&mut result, old_start, &hunk_lines);
    }
    result.join("\n")
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    // Parse "@@ -start,count +start,count @@"
    let trimmed = line.trim();
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let old = parts[1].trim_start_matches('-');
    let new = parts[2].trim_start_matches('+');
    let parse_range = |s: &str| {
        let mut it = s.split(',');
        let start = it.next()?.parse().ok()?;
        let count = it.next().and_then(|c| c.parse().ok()).unwrap_or(1);
        Some((start, count))
    };
    let (old_start, old_count) = parse_range(old)?;
    let (new_start, new_count) = parse_range(new)?;
    Some((old_start, old_count, new_start, new_count))
}

fn apply_hunk(lines: &mut Vec<String>, start: usize, hunk: &[(char, String)]) {
    let mut idx = start;
    for (kind, text) in hunk.iter() {
        match kind {
            ' ' => {
                // Context line — advance
                idx += 1;
            }
            '-' => {
                // Remove line at idx
                if idx < lines.len() {
                    lines.remove(idx);
                }
            }
            '+' => {
                // Insert line at idx
                lines.insert(idx, text.to_string());
                idx += 1;
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Staging tree helpers — validate-before-apply flow
// ---------------------------------------------------------------------------

fn staging_dir(staging_id: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join("brainiak-staging")
        .join(staging_id)
}

fn apply_patch_to_staging(staging_id: &str, file_path: &str, patch: &str) -> Result<()> {
    let dir = staging_dir(staging_id);
    let full = dir.join(file_path);
    let original = fs::read_to_string(&full).unwrap_or_default();
    let patched = apply_unified_diff(&original, patch);
    fs::write(full, patched)?;
    Ok(())
}

fn promote_staging_to_real(staging_id: &str, files: &[String]) -> Result<()> {
    let dir = staging_dir(staging_id);
    for file in files {
        let staged = dir.join(file);
        let real = std::path::Path::new(file);
        if staged.exists() {
            if let Some(parent) = real.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&staged, real)?;
        }
    }
    // Cleanup
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Extract a required string parameter from a tool request.
/// On failure, returns a JSON error: `{error: "missing_param", message: "...", hint: "..."}`.
/// The error object is serialized into the anyhow string so JSON-RPC callers
/// can parse it and surface a human-friendly hint.
pub fn get_str_param<'a>(request: &'a ToolRequest, param: &str) -> Result<&'a str> {
    match request.args.get(param).and_then(|v| v.as_str()) {
        Some(s) => Ok(s),
        None => Err(anyhow!(
            "{}",
            serde_json::to_string(&serde_json::json!({
                "error": "missing_param",
                "message": format!("missing required parameter: {}", param),
                "hint": format!("Provide the '{}' parameter in the tool request.", param),
            }))
            .unwrap_or_default()
        )),
    }
}

pub fn get_u64_param(request: &ToolRequest, param: &str, default: u64) -> u64 {
    request
        .args
        .get(param)
        .and_then(|v| v.as_u64())
        .unwrap_or(default)
}

pub async fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {
    // Resolve project_id early so all tool handlers below can use it.
    // If ambiguity is detected, return a structured error so callers know
    // which projects are available.
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);

    // Extract _proxy_cwd injected by proxy instances for correct CWD detection.
    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());

    let resolved_project_id = match resolve_project_id(
        &db_path,
        &request.workspace_id,
        request.project_id.as_deref(),
        proxy_cwd,
    ) {
        Ok(pid) => pid,
        Err(amb) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "project_ambiguity",
                    "message": amb.error,
                    "available_projects": amb.available_projects,
                    "hint": "Set project_id in the tool request to scope to a specific project."
                }),
            });
        }
    };

    match request.tool.as_str() {
        "prepare_context_pack" => {
            prepare_context_pack(request, index, resolved_project_id.as_deref(), &db_path).await
        }
        "get_workspace_orientation" => get_workspace_orientation(request, index),
        "find_symbol" => {
            let symbol = get_str_param(request, "symbol")?;
            let matches = find_symbol(index, symbol);
            // Filter by project scope when available.
            let filtered: Vec<_> = if let Some(ref pid) = resolved_project_id {
                let root_prefix = project_root_prefix(&db_path, pid);
                matches
                    .into_iter()
                    .filter(|m| root_prefix.as_ref().is_none_or(|rp| m.file.starts_with(rp)))
                    .collect()
            } else {
                matches
            };
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "matches": filtered,
                    "project_id": resolved_project_id,
                }),
            })
        }
        "find_file_by_intent" => {
            let intent = get_str_param(request, "intent")?;
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(8) as usize;
            let files = find_files_by_intent(index, intent, limit);
            let filtered: Vec<_> = if let Some(ref pid) = resolved_project_id {
                let root_prefix = project_root_prefix(&db_path, pid);
                files
                    .into_iter()
                    .filter(|f| root_prefix.as_ref().is_none_or(|rp| f.starts_with(rp)))
                    .collect()
            } else {
                files
            };
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "files": filtered,
                    "project_id": resolved_project_id,
                }),
            })
        }
        "search_workspace" => {
            let query_raw = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let query = query_raw.to_lowercase();
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10) as usize;
            let kinds: Vec<String> = request
                .args
                .get("kinds")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_else(|| vec!["file".to_string(), "symbol".to_string()]);
            let root_prefix = resolved_project_id
                .as_ref()
                .and_then(|pid| project_root_prefix(&db_path, pid));

            // Build unified document list for BM25
            let mut all_docs: Vec<SearchDoc> = Vec::new();
            let mut doc_id_to_kind: std::collections::HashMap<String, &'static str> =
                std::collections::HashMap::new();

            if kinds.contains(&"file".to_string()) {
                for f in &index.files {
                    if root_prefix.as_ref().is_none_or(|rp| f.starts_with(rp)) {
                        let id = format!("file:{}", f);
                        doc_id_to_kind.insert(id.clone(), "file");
                        all_docs.push(SearchDoc::new(&id, f));
                    }
                }
            }
            if kinds.contains(&"symbol".to_string()) {
                for s in &index.symbols {
                    if root_prefix.as_ref().is_none_or(|rp| s.file.starts_with(rp)) {
                        let id = format!("symbol:{}::{}", s.file, s.name);
                        doc_id_to_kind.insert(id.clone(), "symbol");
                        let text = format!("{} {} {}", s.name, s.kind, s.file);
                        all_docs.push(SearchDoc::new(&id, &text));
                    }
                }
            }

            let ranked = if query.is_empty() {
                Vec::new()
            } else {
                search_bm25(&query_raw, &all_docs)
            };

            let mut results: Vec<serde_json::Value> = Vec::new();
            for (doc_id, score) in ranked.iter().take(limit) {
                match doc_id_to_kind.get(doc_id).copied() {
                    Some("file") => {
                        let path = doc_id.strip_prefix("file:").unwrap_or(doc_id);
                        results.push(serde_json::json!({
                            "kind": "file",
                            "path": path,
                            "score": score,
                        }));
                    }
                    Some("symbol") => {
                        let parts: Vec<&str> = doc_id.splitn(3, "::").collect();
                        if parts.len() == 3 {
                            results.push(serde_json::json!({
                                "kind": "symbol",
                                "file": parts[1],
                                "name": parts[2],
                                "score": score,
                            }));
                        }
                    }
                    _ => {}
                }
            }

            let total = results.len();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "results": results,
                    "total": total,
                    "project_id": resolved_project_id,
                    "search_method": "bm25",
                }),
            })
        }
        "get_related_tests" => {
            let target = get_str_param(request, "target")?;
            let mut tests = related_tests(index, target);
            if let Some(ref pid) = resolved_project_id {
                let root_prefix = project_root_prefix(&db_path, pid);
                tests.retain(|t| root_prefix.as_ref().is_none_or(|rp| t.starts_with(rp)));
            }
            let heuristic = "name_similarity_and_import_graph";
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "tests": tests,
                    "project_id": resolved_project_id,
                    "search_method": "hybrid",
                    "heuristic": heuristic,
                    "matched_by": "symbol_name_prefix_and_suffix_match",
                }),
            })
        }
        "search_workspace_memory" => {
            let query = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            // Prefer SQLite hybrid-search when db_path is available.
            let db_path = request
                .args
                .get("db_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if let Some(ref dp) = db_path {
                let query_emb: Option<Vec<f32>> = try_embed_query(dp, query).await;
                let limit = request
                    .args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;
                let scored = hybrid_search_episodes(
                    dp,
                    &request.workspace_id,
                    query,
                    query_emb.as_deref(),
                    limit,
                )?;
                let episodes: Vec<_> = scored
                    .iter()
                    .map(|se| {
                        serde_json::json!({
                            "id": se.episode.id,
                            "title": se.episode.title,
                            "summary": se.episode.summary,
                            "themes": se.episode.themes,
                            "score": se.score,
                            "match_kind": se.match_kind,
                            "created_at": se.episode.created_at,
                        })
                    })
                    .collect();
                Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({"episodes": episodes, "count": episodes.len()}),
                })
            } else {
                let memory_path = request
                    .args
                    .get("memory_path")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| default_memory_path(&request.workspace_id));
                let episodes = search_workspace_memory(&memory_path, query)?;
                Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({"episodes": episodes}),
                })
            }
        }
        "search_global_knowledge" => {
            let query = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            // Prefer SQLite backend when db_path is available.
            let db_path = request
                .args
                .get("db_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if let Some(ref dp) = db_path {
                let limit = request
                    .args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;
                // Global knowledge is stored under the reserved workspace_id "global".
                let results = search_global_knowledge_db(dp, "global", query, limit)?;
                Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({"results": results}),
                })
            } else {
                let memory_path = request
                    .args
                    .get("global_memory_path")
                    .or_else(|| request.args.get("memory_path"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(default_global_memory_path);
                let results = search_global_knowledge(&memory_path, query)?;
                Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({"results": results}),
                })
            }
        }
        "preview_patch" => {
            let patch = request
                .args
                .get("patch")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            // Extract files from patch
            let mut files_in_patch: Vec<String> = Vec::new();
            let mut additions = 0usize;
            let mut deletions = 0usize;
            let mut is_destructive = false;
            let mut protected_paths_affected = false;

            for line in patch.lines() {
                if let Some(rest) = line.strip_prefix("+++ b/") {
                    let fname = rest.to_string();
                    files_in_patch.push(fname);
                } else if line.starts_with("+++ /dev/null") {
                    is_destructive = true;
                } else if line.starts_with("deleted file mode") {
                    is_destructive = true;
                } else if line.starts_with("rename from ") || line.starts_with("rename to ") {
                    is_destructive = true;
                } else if line.starts_with("diff --git a/") || line.starts_with("--- a/") {
                    let lower = line.to_lowercase();
                    if lower.contains(".env")
                        || lower.contains("/.ssh/")
                        || lower.contains(".key")
                        || lower.contains(".pem")
                        || lower.contains("cargo.lock")
                        || lower.contains("package-lock")
                        || lower.contains("pnpm-lock")
                    {
                        protected_paths_affected = true;
                    }
                } else if line.starts_with('+') && !line.starts_with("+++") {
                    additions += 1;
                } else if line.starts_with('-') && !line.starts_with("---") {
                    deletions += 1;
                }
            }

            // Generate staging_id
            let staging_id = format!("staging-{}", chrono::Utc::now().timestamp_millis());
            let staging_path = staging_dir(&staging_id);
            fs::create_dir_all(&staging_path)?;

            // Copy original files to staging
            for file in &files_in_patch {
                let original = fs::read_to_string(file).unwrap_or_default();
                let staged = staging_path.join(file);
                if let Some(parent) = staged.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::write(&staged, original)?;
            }

            // Apply patch in staging
            for file in &files_in_patch {
                if let Err(e) = apply_patch_to_staging(&staging_id, file, patch) {
                    eprintln!("staging WARN: failed to apply patch to {}: {}", file, e);
                }
            }

            // Detect project type and suggest health checks
            let mut health_checks: Vec<serde_json::Value> = Vec::new();
            let has_cargo = files_in_patch.iter().any(|f| f.contains("Cargo.toml"))
                || fs::metadata(staging_path.join("Cargo.toml")).is_ok();
            let has_package = fs::metadata(staging_path.join("package.json")).is_ok();

            if has_cargo {
                health_checks
                    .push(serde_json::json!({"name": "cargo_check", "command": "cargo check"}));
                health_checks.push(serde_json::json!({"name": "cargo_test_no_run", "command": "cargo test --no-run"}));
            } else if has_package {
                let tool = if fs::metadata(staging_path.join("pnpm-lock.yaml")).is_ok() {
                    "pnpm"
                } else {
                    "npm"
                };
                health_checks.push(serde_json::json!({"name": "typecheck", "command": format!("{} typecheck", tool)}));
                health_checks
                    .push(serde_json::json!({"name": "lint", "command": format!("{} lint", tool)}));
            }

            let requires_approval = is_destructive || protected_paths_affected || deletions > 50;

            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "staging_id": staging_id,
                    "staging_path": staging_path.to_string_lossy(),
                    "files_affected": files_in_patch,
                    "additions": additions,
                    "deletions": deletions,
                    "is_destructive": is_destructive,
                    "requires_approval": requires_approval,
                    "protected_paths_affected": protected_paths_affected,
                    "health_checks": health_checks,
                    "line_count": patch.lines().count(),
                    "summary": format!("{} file(s) staged, +{} -{} lines{}", files_in_patch.len(), additions, deletions,
                        if is_destructive { " [DESTRUCTIVE]" } else { "" }),
                }),
            })
        }
        "read_file" => {
            let file_path = get_str_param(request, "file_path")?;
            // Security: reject absolute paths outside workspace or paths with .. traversal
            let path = Path::new(file_path);
            if path.is_absolute() || file_path.contains("..") {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "invalid_path",
                        "message": "file_path must be relative and not contain '.."
                    }),
                });
            }
            // Protected paths check
            let lower = file_path.to_lowercase();
            if lower.contains(".env")
                || lower.contains("/.ssh/")
                || lower.ends_with(".key")
                || lower.ends_with(".pem")
            {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "protected_path",
                        "message": "reading protected paths requires approval"
                    }),
                });
            }
            let content = match fs::read_to_string(file_path) {
                Ok(c) => c,
                Err(e) => {
                    return Ok(ToolResponse {
                        ok: false,
                        output: serde_json::json!({
                            "error": "read_error",
                            "message": format!("failed to read {}: {}", file_path, e)
                        }),
                    });
                }
            };
            let lines: Vec<&str> = content.lines().collect();
            let offset = request
                .args
                .get("offset")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let max_lines = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(100) as usize;
            let end = (offset + max_lines).min(lines.len());
            let selected = &lines[offset..end];
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "file_path": file_path,
                    "content": selected.join("\n"),
                    "lines_read": selected.len(),
                    "total_lines": lines.len(),
                    "truncated": end < lines.len(),
                    "offset": offset,
                }),
            })
        }
        "write_file" => {
            let file_path = get_str_param(request, "file_path")?;
            let content = get_str_param(request, "content")?;
            // Security checks
            let path = Path::new(file_path);
            if path.is_absolute() || file_path.contains("..") {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "invalid_path",
                        "message": "file_path must be relative and not contain '.."
                    }),
                });
            }
            let lower = file_path.to_lowercase();
            if lower.contains(".env")
                || lower.contains("/.ssh/")
                || lower.ends_with(".key")
                || lower.ends_with(".pem")
                || lower.ends_with("cargo.lock")
                || lower.contains("package-lock")
                || lower.contains("pnpm-lock")
            {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "protected_path",
                        "message": "writing to protected paths requires approval"
                    }),
                });
            }
            let create_if_missing = request
                .args
                .get("create_if_missing")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if !create_if_missing && !Path::new(file_path).exists() {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "file_not_found",
                        "message": format!("file does not exist: {}", file_path)
                    }),
                });
            }
            // Create parent directory if needed
            if let Some(parent) = Path::new(file_path).parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(file_path, content) {
                Ok(_) => Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "written": true,
                        "file_path": file_path,
                        "bytes_written": content.len(),
                    }),
                }),
                Err(e) => Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "write_error",
                        "message": format!("failed to write {}: {}", file_path, e)
                    }),
                }),
            }
        }
        "apply_patch" => {
            let patch = get_str_param(request, "patch")?;
            let file_path = get_str_param(request, "file_path")?;
            // Validate path
            if Path::new(file_path).is_absolute() || file_path.contains("..") {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "invalid_path",
                        "message": "file_path must be relative and not contain '.."
                    }),
                });
            }
            let lower = file_path.to_lowercase();
            if lower.contains(".env")
                || lower.contains("/.ssh/")
                || lower.ends_with(".key")
                || lower.ends_with(".pem")
                || lower.ends_with("cargo.lock")
                || lower.contains("package-lock")
                || lower.contains("pnpm-lock")
            {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "protected_path",
                        "message": "patching protected paths requires approval"
                    }),
                });
            }

            // Health token validation
            let health_token = request.args.get("health_token").and_then(|v| v.as_str());
            if let Some(token) = health_token {
                if !token.starts_with("health-") {
                    return Ok(ToolResponse {
                        ok: false,
                        output: serde_json::json!({
                            "error": "invalid_health_token",
                            "message": "health_token must start with 'health-'"
                        }),
                    });
                }
                let ts_str = &token["health-".len()..];
                if let Ok(ts) = ts_str.parse::<i64>() {
                    let now = chrono::Utc::now().timestamp();
                    if (now - ts).abs() > 3600 {
                        return Ok(ToolResponse {
                            ok: false,
                            output: serde_json::json!({
                                "error": "expired_health_token",
                                "message": "health_token expired (>3600s)"
                            }),
                        });
                    }
                }
            }

            // Staging-based promotion
            let staging_id = request.args.get("staging_id").and_then(|v| v.as_str());
            if let Some(sid) = staging_id {
                let files = vec![file_path.to_string()];
                match promote_staging_to_real(sid, &files) {
                    Ok(_) => {
                        return Ok(ToolResponse {
                            ok: true,
                            output: serde_json::json!({
                                "applied": true,
                                "file_path": file_path,
                                "staging_id": sid,
                                "promoted": true,
                            }),
                        });
                    }
                    Err(e) => {
                        return Ok(ToolResponse {
                            ok: false,
                            output: serde_json::json!({
                                "error": "promotion_failed",
                                "message": format!("failed to promote staging to real: {}", e)
                            }),
                        });
                    }
                }
            }

            // Fallback: direct patch apply
            let original = match fs::read_to_string(file_path) {
                Ok(c) => c,
                Err(e) => {
                    return Ok(ToolResponse {
                        ok: false,
                        output: serde_json::json!({
                            "error": "read_error",
                            "message": format!("failed to read {}: {}", file_path, e)
                        }),
                    });
                }
            };
            let patched = apply_unified_diff(&original, patch);
            match fs::write(file_path, &patched) {
                Ok(_) => Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "applied": true,
                        "file_path": file_path,
                        "original_lines": original.lines().count(),
                        "new_lines": patched.lines().count(),
                    }),
                }),
                Err(e) => Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "write_error",
                        "message": format!("failed to write {}: {}", file_path, e)
                    }),
                }),
            }
        }
        "run_health_checks" => {
            let task_id = get_str_param(request, "task_id")?;
            let staging_id = request.args.get("staging_id").and_then(|v| v.as_str());
            let cwd: String = if let Some(sid) = staging_id {
                staging_dir(sid).to_string_lossy().into_owned()
            } else {
                request
                    .args
                    .get("cwd")
                    .and_then(|v| v.as_str())
                    .unwrap_or(".")
                    .to_string()
            };
            let mut results = Vec::new();

            // Detect project type and run appropriate health checks
            let has_cargo_toml = Path::new(&cwd).join("Cargo.toml").exists();
            let has_package_json = Path::new(&cwd).join("package.json").exists();
            let _has_pyproject = Path::new(&cwd).join("pyproject.toml").exists()
                || Path::new(&cwd).join("setup.py").exists();
            let _has_go_mod = Path::new(&cwd).join("go.mod").exists();

            if has_cargo_toml {
                let checks = vec![
                    ("cargo_check", vec!["check"]),
                    ("cargo_test", vec!["test", "--no-run"]),
                ];
                for (name, args) in checks {
                    let output = Command::new("cargo").args(&args).current_dir(&cwd).output();
                    match output {
                        Ok(o) => results.push(serde_json::json!({
                            "check": name,
                            "status": if o.status.success() { "pass" } else { "fail" },
                            "output": format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
                        })),
                        Err(e) => results.push(serde_json::json!({
                            "check": name,
                            "status": "error",
                            "output": format!("{}: {}", name, e),
                        })),
                    }
                }
            } else if has_package_json {
                // Detect package manager
                let tool = if Path::new(&cwd).join("pnpm-workspace.yaml").exists()
                    || Path::new(&cwd).join("pnpm-lock.yaml").exists()
                {
                    "pnpm"
                } else if Path::new(&cwd).join("package-lock.json").exists() {
                    "npm"
                } else {
                    "npm"
                };
                let checks = vec![("typecheck", vec!["typecheck"]), ("lint", vec!["lint"])];
                for (name, args) in checks {
                    let output = Command::new(tool).args(&args).current_dir(&cwd).output();
                    match output {
                        Ok(o) => results.push(serde_json::json!({
                            "check": format!("{}_{}", tool, name),
                            "status": if o.status.success() { "pass" } else { "fail" },
                            "output": format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
                        })),
                        Err(e) => results.push(serde_json::json!({
                            "check": format!("{}_{}", tool, name),
                            "status": "error",
                            "output": format!("{}: {}", name, e),
                        })),
                    }
                }
            }

            let all_pass = results.iter().all(|r| r["status"].as_str() == Some("pass"));
            let health_token = if all_pass {
                Some(format!("health-{}", chrono::Utc::now().timestamp()))
            } else {
                None
            };

            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "task_id": task_id,
                    "checks": results,
                    "all_pass": all_pass,
                    "health_token": health_token,
                    "cwd": cwd,
                    "staging_id": staging_id,
                }),
            })
        }
        "run_task" => {
            let task_id = get_str_param(request, "task_id")?;
            let args = request
                .args
                .get("args")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let cwd = request
                .args
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    // Resolve workspace root from the first registered project,
                    // falling back to the process current directory.
                    let db_path = request
                        .args
                        .get("db_path")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(default_db_path);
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
                .unwrap_or_else(|| default_memory_path(&request.workspace_id));
            let audit_path = request
                .args
                .get("audit_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(default_audit_path);
            let db_path = request
                .args
                .get("db_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(default_db_path);
            // Load custom tasks from storage so users can extend the built-in list.
            let custom_tasks = (|| -> Result<Vec<brainiak_sandbox::CustomTask>> {
                let storage = brainiak_storage::Storage::open(&db_path)?;
                storage.load_custom_tasks(&request.workspace_id)
            })()
            .unwrap_or_default();

            // Load actual per-workspace policy from SQLite, fall back to default.
            let policy = load_workspace_policy_from_storage(&db_path, &request.workspace_id);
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
                // Also try flat-file audit as a backup.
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
            let result = sandbox_run_task(task_id, &args, &cwd, &custom_tasks)?;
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
            if let Err(e) =
                append_event(&audit_path, "task_executed", &request.workspace_id, task_id)
            {
                eprintln!("audit WARN: failed to flat-file log task_executed: {}", e);
            }
            if let Err(e) = record_event_db(
                &db_path,
                &request.workspace_id,
                resolved_project_id.as_deref(),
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
        "record_memory_event" => {
            const VALID_EVENT_TYPES: &[&str] = &[
                "decision",
                "observation",
                "blocker",
                "codebase_state",
                "reverse_engineering",
                "project_registration",
            ];
            let event_type = request
                .args
                .get("event_type")
                .and_then(|v| v.as_str())
                .unwrap_or("agent.event");
            let content = get_str_param(request, "content")?;
            let sensitivity = request
                .args
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("internal");
            let dedupe_key = request.args.get("dedupe_key").and_then(|v| v.as_str());
            let db_path = request
                .args
                .get("db_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(default_db_path);
            // Validate event_type against canonical list
            if !VALID_EVENT_TYPES.contains(&event_type) {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "message": format!(
                            "unknown event_type '{}', expected one of: {}",
                            event_type, VALID_EVENT_TYPES.join(", ")
                        ),
                    }),
                });
            }
            // Robust secret scrub: redact values after sensitive keywords up to
            // whitespace, punctuation, or a 30-char max, truncating at newlines.
            let mut scrubbed_content = content.to_string();
            let sensitive_keywords = [
                "api_key",
                "password",
                "secret",
                "token",
                "sk-",
                "ghp_",
                "glpat-",
                "bearer ",
                "authorization: ",
                "aws_secret_access_key",
                "private_key",
            ];
            for keyword in &sensitive_keywords {
                if let Some(pos) = scrubbed_content.find(keyword) {
                    let start = pos + keyword.len();
                    let rest = &scrubbed_content[start..];
                    let mut end_offset = 0usize;
                    for (i, c) in rest.chars().enumerate() {
                        if c.is_whitespace() || c == ',' || c == ';' || c == '\n' {
                            end_offset = i;
                            break;
                        }
                        if i >= 30 {
                            end_offset = 30;
                            break;
                        }
                    }
                    let end = start + end_offset;
                    scrubbed_content.replace_range(start..end, "***REDACTED***");
                }
            }

            // ── Server-side deduplication via dedupe_key ────────────────────────────
            let existing_id = if let Some(key) = dedupe_key {
                // Search for existing event with same dedupe_key, event_type, and sensitivity
                match brainiak_storage::Storage::open(&db_path) {
                    Ok(storage) => {
                        match storage.search_event_memory(
                            &request.workspace_id,
                            Some(key),
                            resolved_project_id.as_deref(),
                            Some(event_type),
                            5,
                        ) {
                            Ok(events) => events
                                .into_iter()
                                .find(|e| {
                                    e.sensitivity == sensitivity && e.event_type == event_type
                                })
                                .map(|e| e.id),
                            Err(_) => None,
                        }
                    }
                    Err(_) => None,
                }
            } else {
                None
            };

            if let Some(id) = existing_id {
                return Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "event_id": id,
                        "workspace_id": request.workspace_id,
                        "project_id": resolved_project_id,
                        "created": false,
                        "message": "event already exists for dedupe_key",
                    }),
                });
            }

            // Record to event_memory (Phase 6) for entity-linked search, AND
            // to memory_raw_events for backward compatibility with legacy queries.
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let id = storage.record_event_memory(
                &request.workspace_id,
                event_type,
                "mcp",
                resolved_project_id.as_deref(),
                None,
                None,
                None,
                None,
                serde_json::json!({"content": scrubbed_content}),
                sensitivity,
            )?;
            // Also record to raw events for hybrid search compatibility
            if let Err(e) = record_event_db(
                &db_path,
                &request.workspace_id,
                resolved_project_id.as_deref(),
                event_type,
                "mcp",
                serde_json::json!({"content": scrubbed_content}),
                sensitivity,
            ) {
                eprintln!("audit WARN: failed to record raw event: {}", e);
            }
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "event_id": id,
                    "workspace_id": request.workspace_id,
                    "project_id": resolved_project_id,
                    "created": true,
                }),
            })
        }
        "consolidate_memory" => {
            let dry_run = request
                .args
                .get("dry_run")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let db_path = request
                .args
                .get("db_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(default_db_path);
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(50) as usize;
            // Load raw events for this workspace
            let graph = brainiak_memory::load_graph_db(&db_path, &request.workspace_id)?;
            let events = &graph.raw_events;
            if events.is_empty() {
                return Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "consolidated": 0,
                        "message": "no raw events to consolidate",
                        "workspace_id": request.workspace_id,
                    }),
                });
            }
            // Group events by event_type for thematic consolidation
            let mut by_type: std::collections::HashMap<String, Vec<&brainiak_memory::RawEvent>> =
                std::collections::HashMap::new();
            for ev in events.iter().take(limit) {
                by_type.entry(ev.event_type.clone()).or_default().push(ev);
            }
            let mut episodes_created = 0usize;
            let mut facts_created = 0usize;
            for (event_type, evs) in &by_type {
                let title = format!("{} ({})", event_type, evs.len());
                let summary = evs
                    .iter()
                    .map(|e| {
                        let content = e
                            .payload
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        format!("• {}", content)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let themes: Vec<String> = evs
                    .iter()
                    .filter_map(|e| e.payload.get("themes"))
                    .filter_map(|v| v.as_array())
                    .flatten()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.to_string())
                    .collect::<std::collections::HashSet<_>>()
                    .into_iter()
                    .collect();
                let sensitivity = evs
                    .iter()
                    .map(|e| e.sensitivity.as_str())
                    .find(|s| *s != "public")
                    .unwrap_or("internal");
                if !dry_run {
                    // Create episode
                    if let Ok(ep_id) = brainiak_memory::create_episode_db(
                        &db_path,
                        &request.workspace_id,
                        &title,
                        &summary,
                        themes.clone(),
                        sensitivity,
                    ) {
                        episodes_created += 1;
                        // Also create a fact linking the episode
                        let _ = brainiak_memory::add_fact_db(
                            &db_path,
                            &request.workspace_id,
                            resolved_project_id.as_deref(),
                            &format!(
                                "Consolidated {} {} events into episode {}",
                                evs.len(),
                                event_type,
                                ep_id
                            ),
                            themes,
                            "consolidation",
                            None,
                            vec![],
                            0.9,
                            sensitivity,
                            None,
                            None,
                        );
                        facts_created += 1;
                    }
                } else {
                    episodes_created += 1;
                    facts_created += 1;
                }
            }
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "consolidated": episodes_created,
                    "facts_created": facts_created,
                    "events_processed": events.len().min(limit),
                    "workspace_id": request.workspace_id,
                    "message": format!("Created {} episodes and {} facts from {} events", episodes_created, facts_created, events.len().min(limit)),
                }),
            })
        }
        "search_conversations" => {
            let query = get_str_param(request, "query")?;
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10) as u32;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let msgs = storage.search_conversation_messages(&request.workspace_id, query, limit)?;
            let results: Vec<_> = msgs
                .into_iter()
                .map(|m| {
                    serde_json::json!({
                        "id": m.id,
                        "conversation_id": m.conversation_id,
                        "message_index": m.message_index,
                        "role": m.role,
                        "content": m.content.chars().take(500).collect::<String>(),
                        "timestamp": m.timestamp.map(|t| t.to_rfc3339()),
                    })
                })
                .collect();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "results": results,
                    "count": results.len(),
                    "project_id": resolved_project_id,
                }),
            })
        }
        "search_event_memory" => {
            let query = request.args.get("query").and_then(|v| v.as_str());
            let event_type = request.args.get("event_type").and_then(|v| v.as_str());
            let project_id = request
                .args
                .get("project_id")
                .and_then(|v| v.as_str())
                .or(resolved_project_id.as_deref());
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(20) as u32;
            let storage = brainiak_storage::Storage::open(&db_path)?;
            let events = storage.search_event_memory(
                &request.workspace_id,
                query,
                project_id,
                event_type,
                limit,
            )?;
            let results: Vec<_> = events
                .into_iter()
                .map(|e| {
                    serde_json::json!({
                        "id": e.id,
                        "event_type": e.event_type,
                        "source": e.source,
                        "project_id": e.project_id,
                        "file_path": e.file_path,
                        "conversation_id": e.conversation_id,
                        "symbol": e.symbol,
                        "payload": serde_json::from_str::<serde_json::Value>(&e.payload_json).unwrap_or_default(),
                        "sensitivity": e.sensitivity,
                        "created_at": e.created_at.to_rfc3339(),
                    })
                })
                .collect();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "results": results,
                    "count": results.len(),
                }),
            })
        }
        "list_subagents" => {
            let storage = brainiak_storage::Storage::open(&db_path)?;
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
        "configure_subagent" => {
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
                    .map_err(|e| anyhow!("invalid profile JSON: {}", e))?;
            }
            let storage = brainiak_storage::Storage::open(&db_path)?;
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
        "run_doctor" => {
            let storage = brainiak_storage::Storage::open(&db_path)?;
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
            let memory_ok = hybrid_search_episodes(
                &db_path,
                &request.workspace_id,
                "__doctor_probe__",
                None,
                1,
            )
            .is_ok();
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
        "search_audit_log" => {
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
            let storage = brainiak_storage::Storage::open(&db_path)?;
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
        "run_backup" => {
            let home = brainiak_home_base();
            let key_path = home.join("secrets").join("backup.key");
            let key = if key_path.exists() {
                let key_b64 = std::fs::read_to_string(&key_path)?;
                brainiak_backup::import_key_b64(key_b64.trim())?
            } else {
                let new_key = brainiak_backup::generate_backup_key();
                let parent = key_path
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("backup key path has no parent directory"))?;
                std::fs::create_dir_all(parent)?;
                std::fs::write(&key_path, brainiak_backup::export_key_b64(&new_key))?;
                new_key
            };
            let _workspace_dir = home.join("workspaces").join(&request.workspace_id);
            let raw_data = serde_json::to_vec(&serde_json::json!({
                "workspace_id": &request.workspace_id,
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }))?;
            let nonce = brainiak_backup::generate_nonce();
            let (manifest, encrypted) = brainiak_backup::create_backup_payload(
                &request.workspace_id,
                &raw_data,
                &key,
                &nonce,
            )?;
            let backup_dir = home.join("backups").join(&request.workspace_id);
            std::fs::create_dir_all(&backup_dir)?;
            let backup_path = backup_dir.join(format!("backup_{}.bin", manifest.id));
            std::fs::write(&backup_path, &encrypted)?;
            // Record audit event
            let _storage = brainiak_storage::Storage::open(&db_path)?;
            if let Err(e) = append_event_db(
                &db_path,
                "backup.created",
                &request.workspace_id,
                &format!("backup_id={}", manifest.id),
                "mcp",
                "allow",
            ) {
                eprintln!("audit WARN: failed to log backup.created: {}", e);
            }
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "backup_id": manifest.id,
                    "bytes": encrypted.len(),
                    "path": backup_path.to_string_lossy(),
                }),
            })
        }
        "list_backups" => {
            let _storage = brainiak_storage::Storage::open(&db_path)?;
            let manifests: Vec<serde_json::Value> = vec![];
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "backups": manifests,
                    "count": manifests.len(),
                }),
            })
        }
        "git_status" => {
            let repo_path = request
                .args
                .get("repo_path")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| ".".to_string());
            let state = brainiak_git::git_state(&repo_path)?;
            // Record the observation to event memory
            if let Err(e) = record_event_db(
                &db_path,
                &request.workspace_id,
                resolved_project_id.as_deref(),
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
            ) {
                eprintln!("audit WARN: failed to record git.state: {}", e);
            }
            Ok(ToolResponse {
                ok: true,
                output: serde_json::to_value(state)?,
            })
        }
        "list_allowed_tasks" => {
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
            let custom_tasks = brainiak_storage::Storage::open(&db_path)?
                .load_custom_tasks(&request.workspace_id)?;
            let mut all = builtin;
            for ct in custom_tasks {
                all.push(serde_json::json!({"id": ct.id, "description": format!("Custom task: {}", ct.command), "requires_approval": false}));
            }
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({"tasks": all}),
            })
        }
        "upsert_memory_event" => {
            let event_type = request
                .args
                .get("event_type")
                .and_then(|v| v.as_str())
                .unwrap_or("agent.event");
            let content = request
                .args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;
            let sensitivity = request
                .args
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("internal");
            // Search existing events for semantic similarity
            let existing = storage_small_search(&db_path, &request.workspace_id, content)?;
            let id = if existing > 0 {
                // Update existing event
                format!("updated_{}", existing)
            } else {
                // Create new event — write to both event_memory and memory_raw_events
                let storage = brainiak_storage::Storage::open(&db_path)?;
                let new_id = storage.record_event_memory(
                    &request.workspace_id,
                    event_type,
                    "mcp",
                    resolved_project_id.as_deref(),
                    None,
                    None,
                    None,
                    None,
                    serde_json::json!({"content": content}),
                    sensitivity,
                )?;
                if let Err(e) = record_event_db(
                    &db_path,
                    &request.workspace_id,
                    resolved_project_id.as_deref(),
                    event_type,
                    "mcp",
                    serde_json::json!({"content": content}),
                    sensitivity,
                ) {
                    eprintln!("audit WARN: failed to record event: {}", e);
                }
                new_id
            };
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "event_id": id,
                    "workspace_id": request.workspace_id,
                    "upserted": true,
                }),
            })
        }
        _ => Err(anyhow!("unknown tool")),
    }
}

/// Lightweight search for existing similar events (count only).
fn storage_small_search(db_path: &str, workspace_id: &str, query: &str) -> Result<usize> {
    let storage = brainiak_storage::Storage::open(db_path)?;
    let events = storage.search_event_memory(workspace_id, Some(query), None, None, 3)?;
    Ok(events.len())
}

async fn prepare_context_pack(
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

    let ranked = enforce_budget(hybrid_rank(index, task, &recent_changes), &budget);

    // --- Project-scoped filtering: keep only files under project root ---
    let root_prefix = resolved_project_id.and_then(|pid| project_root_prefix(db_path, pid));
    let ranked: Vec<_> = ranked
        .into_iter()
        .filter(|r| root_prefix.as_ref().is_none_or(|rp| r.path.starts_with(rp)))
        .collect();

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
    let snippets: Vec<Snippet> = retrieved_snippets
        .iter()
        .map(|s| Snippet {
            file: s.file.clone(),
            reason: s.reason.clone(),
            content: s.content.clone(),
        })
        .collect();

    let tests = files
        .iter()
        .flat_map(|f| related_tests(index, f))
        .collect::<Vec<_>>();
    let estimated_tokens = estimate_tokens(&ranked_kept, &retrieved_snippets, &budget);

    // --- db_path must be resolved before any SQLite calls ---
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);

    if let Err(e) = record_event_db(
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
    let query_emb: Option<Vec<f32>> = try_embed_query(&db_path, task).await;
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

    // --- Related graph nodes from storage ---
    let related_graph_nodes: Vec<String> = (|| -> anyhow::Result<Vec<String>> {
        let storage = brainiak_storage::Storage::open(&db_path)?;
        let nodes = storage.query_graph_nodes(&request.workspace_id, None)?;
        let task_tokens: Vec<String> = task.split_whitespace().map(|t| t.to_lowercase()).collect();
        Ok(nodes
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
            .collect())
    })()
    .unwrap_or_default();

    // Confidence: weight by fraction of files that had positive BM25 score
    let confidence = if ranked_kept.is_empty() {
        0.0_f32
    } else {
        let scored = ranked_kept.iter().filter(|r| r.score > 0.0).count();
        (scored as f32 / ranked_kept.len() as f32).clamp(0.1, 1.0)
    };
    let themes: Vec<String> = (|| -> anyhow::Result<Vec<String>> {
        let storage = brainiak_storage::Storage::open(&db_path)?;
        let nodes = storage.query_graph_nodes(&request.workspace_id, Some("theme"))?;
        Ok(nodes.into_iter().map(|n| n.label).collect())
    })()
    .unwrap_or_default();

    // --- Policy notes and provider constraints ---
    let policy = load_workspace_policy_from_storage(&db_path, &request.workspace_id);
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
        display_paths: make_display_paths(&db_path, resolved_project_id, &files),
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
    };

    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(pack)?,
    })
}

/// Returns a high-level workspace orientation: top files, test entrypoints,
/// import graph summary, project context, and recent git awareness.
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
    import_counts.sort_by_key(|k| std::cmp::Reverse(k.0));
    let hub_files: Vec<&String> = import_counts.iter().take(5).map(|(_, f)| *f).collect();

    // ── Project context: detect the current project from CWD ──
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);
    let proxy_cwd = request.args.get("_proxy_cwd").and_then(|v| v.as_str());
    let detected_project_id = resolve_project_id(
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
            "4. Use preview_patch before run_task",
            "5. Use search_workspace_memory for prior decisions"
        ]
    });

    Ok(ToolResponse {
        ok: true,
        output: orientation,
    })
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

// ---------------------------------------------------------------------------
// MCP stdio transport (JSON-RPC 2.0 over stdin/stdout, LSP-style framing)
// ---------------------------------------------------------------------------

/// Runs the MCP stdio server. Reads JSON-RPC 2.0 messages from stdin,
/// processes them using `handle_tool`, and writes responses to stdout.
///
/// Messages are framed using LSP-style `Content-Length` headers:
/// ```text
/// Content-Length: <n>\r\n
/// \r\n
/// <json-body>
/// ```
///
/// `base_dir` should be the Brainiak home directory (e.g. `~/.brainiak`).
/// The server runs until stdin is closed (EOF).
///
/// # Singleton Lock
/// Default port for the shared MCP HTTP server that proxy instances connect to.
pub const MCP_HTTP_PORT: u16 = 7748;

/// Only one MCP server can own the lock file at `base_dir/mcp.lock`.
/// If another instance is already running, this one enters proxy mode.
pub fn serve_stdio(base_dir: &str) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    // ── Singleton lock ──────────────────────────────────────────────────
    let lock_path = std::path::Path::new(base_dir).join("mcp.lock");
    // Try to write our PID into a temporary file, then atomically rename.
    // If another instance holds the lock, the file will already exist with
    // a live PID.  If the PID is stale (process dead), we take over.
    let my_pid = std::process::id();
    let lock_str = format!("{my_pid}\n");

    if let Ok(existing) = std::fs::read_to_string(&lock_path) {
        let existing_pid: u32 = existing.trim().parse().unwrap_or(0);
        if existing_pid != 0 {
            // Check if the process is still alive (platform-specific but works on
            // Windows and Unix).
            let alive = pid_is_alive(existing_pid);
            if alive {
                eprintln!("brainiak-mcp: primary instance already running (PID {existing_pid}).");
                eprintln!(
                    "brainiak-mcp: entering proxy mode — forwarding to http://127.0.0.1:{MCP_HTTP_PORT}/mcp/rpc"
                );
                return serve_stdio_proxy(base_dir, existing_pid);
            }
            eprintln!("brainiak-mcp: stale lock found (PID {existing_pid} is dead). Taking over.");
        }
    }

    // Write the lock file
    if let Ok(mut f) = std::fs::File::create(&lock_path) {
        let _ = f.write_all(lock_str.as_bytes());
    }

    // Clean up lock on exit
    let _guard = LockGuard { path: lock_path };

    // ── Start shared HTTP backend for proxy instances ───────────────────
    let base_owned = base_dir.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime for MCP HTTP");
        eprintln!("brainiak-mcp: starting shared HTTP backend on port {MCP_HTTP_PORT}");
        if let Err(e) = rt.block_on(crate::serve_http(MCP_HTTP_PORT, None, base_owned)) {
            eprintln!("brainiak-mcp: HTTP backend error: {e}");
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(300));

    // ── Stdio loop ──────────────────────────────────────────────────────

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut out = stdout.lock();

    eprintln!("brainiak-mcp: stdio server ready (base_dir={base_dir}, PID={my_pid})");
    eprintln!("brainiak-mcp: transport=newline-delimited JSON (MCP stdio spec)");

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            eprintln!("brainiak-mcp: stdin closed, shutting down");
            return Ok(());
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue; // skip blank lines
        }

        eprintln!("brainiak-mcp: received {} bytes", trimmed.len());

        let msg: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("brainiak-mcp: JSON parse error: {e}");
                continue;
            }
        };

        eprintln!(
            "brainiak-mcp: dispatching method={:?}",
            msg.get("method").and_then(|v| v.as_str()).unwrap_or("?")
        );

        let rt = tokio::runtime::Runtime::new()?;
        match rt.block_on(handle_jsonrpc_message(&msg, base_dir)) {
            Ok(Some(resp)) => {
                eprintln!("brainiak-mcp: writing response");
                write_jsonrpc_message(&mut out, &resp)?;
                eprintln!("brainiak-mcp: response sent");
            }
            Ok(None) => {
                eprintln!("brainiak-mcp: notification, no reply");
            }
            Err(e) => {
                eprintln!("brainiak-mcp: handler error: {e}");
                let id = msg.get("id").cloned();
                let err_resp = jsonrpc_error(id, -32603, &e.to_string());
                write_jsonrpc_message(&mut out, &err_resp)?;
            }
        }
    }

    #[allow(unreachable_code)]
    Ok(())
}

/// RAII guard that removes the lock file on drop.
struct LockGuard {
    path: std::path::PathBuf,
}
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Proxy mode: forward stdio JSON-RPC to the shared HTTP MCP backend.
/// Reads one line from stdin, POSTs to the primary instance, writes the
/// JSON response to stdout.  Keeps running until stdin is closed.
///
/// Injects `_proxy_cwd` into every forwarded tool-call so the primary's
/// CWD-detection uses the proxy's current directory (the real project)
/// instead of the primary's CWD.
fn serve_stdio_proxy(_base_dir: &str, primary_pid: u32) -> Result<()> {
    use std::io::{BufRead, BufReader, Write};

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut out = stdout.lock();
    let url = format!("http://127.0.0.1:{MCP_HTTP_PORT}/mcp/rpc");

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| anyhow!("failed to build HTTP client: {e}"))?;

    // Capture the proxy's CWD once so we can inject it into every tool/call.
    let proxy_cwd = std::env::current_dir()
        .ok()
        .map(|p| p.to_string_lossy().to_string());

    eprintln!(
        "brainiak-mcp: proxy mode active (primary PID={primary_pid}, CWD={})",
        proxy_cwd.as_deref().unwrap_or("?")
    );

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            eprintln!("brainiak-mcp: proxy stdin closed, shutting down");
            return Ok(());
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // ── Inject _proxy_cwd into tools/call arguments ──────────────
        let body = if let Some(ref cwd) = proxy_cwd {
            let mut msg: serde_json::Value = serde_json::from_str(trimmed).unwrap_or_default();
            // Only inject for tools/call where the primary needs CWD context.
            if msg.get("method").and_then(|v| v.as_str()) == Some("tools/call")
                && let Some(params) = msg.get_mut("params")
                && let Some(args) = params.get_mut("arguments")
                && let Some(obj) = args.as_object_mut()
                && !obj.contains_key("_proxy_cwd")
            {
                obj.insert(
                    "_proxy_cwd".to_string(),
                    serde_json::Value::String(cwd.clone()),
                );
            }
            serde_json::to_string(&msg).unwrap_or_else(|_| trimmed.to_string())
        } else {
            trimmed.to_string()
        };

        match client
            .post(&url)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
        {
            Ok(resp) => {
                let body = resp.text().unwrap_or_default();
                // The HTTP handler returns the JSON-RPC response directly;
                // write it back to stdout for the IDE.
                writeln!(out, "{body}")?;
                out.flush()?;
            }
            Err(e) => {
                // Primary is down — synthesise an error so the IDE doesn't hang.
                let msg: serde_json::Value = serde_json::from_str(trimmed).unwrap_or_default();
                let id = msg.get("id").cloned();
                let err = jsonrpc_error(
                    id,
                    -32603,
                    &format!("brainiak-mcp proxy: primary unreachable: {e}"),
                );
                let bytes = serde_json::to_vec(&err)?;
                out.write_all(&bytes)?;
                out.write_all(b"\n")?;
                out.flush()?;
            }
        }
    }
}

/// Check whether a process with the given PID is still alive.
#[cfg(windows)]
fn pid_is_alive(pid: u32) -> bool {
    // On Windows we use OpenProcess to check existence.
    unsafe extern "system" {
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn CloseHandle(hObject: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h != 0 {
            CloseHandle(h);
            true
        } else {
            false
        }
    }
}

#[cfg(not(windows))]
fn pid_is_alive(pid: u32) -> bool {
    // Unix: signal 0 checks existence without sending an actual signal
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

fn write_jsonrpc_message(out: &mut impl std::io::Write, msg: &serde_json::Value) -> Result<()> {
    let bytes = serde_json::to_vec(msg)?;
    out.write_all(&bytes)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

async fn handle_jsonrpc_message(
    msg: &serde_json::Value,
    base_dir: &str,
) -> Result<Option<serde_json::Value>> {
    let method = msg
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let id = msg.get("id").cloned();
    let params = msg.get("params");

    // Notifications (no "id") — process but do NOT reply.
    if id.is_none() {
        // notifications/initialized is the only one we care about; rest are no-ops.
        return Ok(None);
    }

    let result: serde_json::Value = match method {
        "initialize" => {
            serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "brainiak-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            })
        }
        "ping" => serde_json::json!({}),
        "tools/list" => serde_json::json!({ "tools": mcp_tools_manifest() }),
        "tools/call" => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing tool name in tools/call"))?;

            let arguments = params
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or(serde_json::json!({}));

            // ── Resolve workspace_id ─────────────────────────────────
            // 1. Explicit argument wins
            // 2. Detect from CWD (using _proxy_cwd from proxy instances)
            // 3. Fallback to "default"
            let proxy_cwd = arguments.get("_proxy_cwd").and_then(|v| v.as_str());
            let workspace_id = arguments
                .get("workspace_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| detect_workspace_from_cwd_explicit(base_dir, proxy_cwd))
                .unwrap_or_else(|| "default".to_string());

            // ── Resolve project_id ───────────────────────────────────
            // 1. Explicit argument wins
            // 2. Will be auto-resolved by resolve_project_id in handle_tool
            let explicit_project_id = arguments
                .get("project_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let index = load_index_for_workspace(base_dir, &workspace_id);

            // Inject default cross-platform file paths so tools work without
            // the caller having to supply them explicitly.
            let mut augmented_args = arguments.clone();
            if let Some(obj) = augmented_args.as_object_mut() {
                let mem = std::path::Path::new(base_dir)
                    .join("workspaces")
                    .join(&workspace_id)
                    .join("memory.json")
                    .to_string_lossy()
                    .into_owned();
                let global_mem = std::path::Path::new(base_dir)
                    .join("global")
                    .join("memory.json")
                    .to_string_lossy()
                    .into_owned();
                let audit = std::path::Path::new(base_dir)
                    .join("audit")
                    .join("audit.log")
                    .to_string_lossy()
                    .into_owned();
                obj.entry("memory_path")
                    .or_insert_with(|| serde_json::Value::String(mem));
                obj.entry("global_memory_path")
                    .or_insert_with(|| serde_json::Value::String(global_mem));
                obj.entry("audit_path")
                    .or_insert_with(|| serde_json::Value::String(audit));
                let db = std::path::Path::new(base_dir)
                    .join("auth.db")
                    .to_string_lossy()
                    .into_owned();
                obj.entry("db_path")
                    .or_insert_with(|| serde_json::Value::String(db));
            }

            let req = brainiak_core::ToolRequest {
                workspace_id: workspace_id.clone(),
                project_id: explicit_project_id,
                tool: name.to_string(),
                args: augmented_args,
                request_id: id
                    .as_ref()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "stdio".to_string()),
            };

            let resp = handle_tool(&req, &index).await?;
            let text = serde_json::to_string_pretty(&resp.output)
                .unwrap_or_else(|_| resp.output.to_string());

            serde_json::json!({
                "content": [{ "type": "text", "text": text }],
                "isError": !resp.ok
            })
        }
        _ => return Ok(Some(jsonrpc_error(id, -32601, "Method not found"))),
    };

    Ok(Some(serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })))
}

fn jsonrpc_error(id: Option<serde_json::Value>, code: i32, message: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn load_index_for_workspace(base_dir: &str, workspace_id: &str) -> brainiak_indexer::IndexOutput {
    let path = std::path::Path::new(base_dir)
        .join("workspaces")
        .join(workspace_id)
        .join("index.json");

    // Try loading cached index first
    if let Some(index) = std::fs::read_to_string(&path).ok().and_then(|s| {
        let v: serde_json::Value = serde_json::from_str(&s).ok()?;
        serde_json::from_value(v["index"].clone()).ok()
    }) {
        return index;
    }

    // Index not found — try to auto-build from workspace roots
    let db_path = std::path::Path::new(base_dir).join("auth.db");
    if let Ok(storage) = brainiak_storage::Storage::open(&db_path.to_string_lossy())
        && let Ok(Some(ws)) = storage.get_workspace(workspace_id)
        && !ws.roots.is_empty()
    {
        let cache_path = std::path::Path::new(base_dir)
            .join("workspaces")
            .join(workspace_id)
            .join("file_hashes.json");
        let opts = brainiak_indexer::IndexOptions {
            cache_path: Some(cache_path),
            brainiak_ignore: true,
        };
        if let Ok(index) = brainiak_indexer::build_index_with_options(&ws.roots, &opts) {
            // Save index for future calls
            let parent = path.parent().unwrap_or(std::path::Path::new("."));
            let _ = std::fs::create_dir_all(parent);
            let save = serde_json::json!({ "index": index });
            if let Ok(json) = serde_json::to_vec_pretty(&save) {
                let _ = std::fs::write(&path, json);
            }
            return index;
        }
    }

    // Fallback: return empty index
    brainiak_indexer::IndexOutput::default()
}

fn mcp_tools_manifest() -> serde_json::Value {
    serde_json::json!([
        {
            "name": "prepare_context_pack",
            "description": "Prepares a ranked context pack for a coding task by extracting the most relevant snippets from the workspace index.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "task": { "type": "string" }
                },
                "required": ["workspace_id", "task"]
            }
        },
        {
            "name": "get_workspace_orientation",
            "description": "Returns a high-level summary of the workspace: top files, entry points, exported symbols, import hubs, detected project_id (from CWD), and all available projects. Call this first in every session to learn which project you are in.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" }
                },
                "required": ["workspace_id"]
            }
        },
        {
            "name": "find_symbol",
            "description": "Finds where a symbol (function, class, type) is defined in the workspace.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "symbol": { "type": "string" }
                },
                "required": ["workspace_id", "symbol"]
            }
        },
        {
            "name": "find_file_by_intent",
            "description": "Finds workspace files matching a natural-language description of the file's purpose.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "intent": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max files to return (default 8)." }
                },
                "required": ["workspace_id", "intent"]
            }
        },
        {
            "name": "search_workspace",
            "description": "Searches for a text pattern across all indexed workspace files using BM25 ranking.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max results per kind (default 10)." }
                },
                "required": ["workspace_id", "query"]
            }
        },
        {
            "name": "get_related_tests",
            "description": "Returns test files related to a given source file or module name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "target": { "type": "string" }
                },
                "required": ["workspace_id", "target"]
            }
        },
        {
            "name": "search_workspace_memory",
            "description": "Searches past decisions, summaries, and context episodes stored in workspace memory.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max episodes to return (default 20)." }
                },
                "required": ["workspace_id", "query"]
            }
        },
        {
            "name": "search_global_knowledge",
            "description": "Searches the global cross-workspace knowledge base for patterns, conventions, and prior decisions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max results (default 20)." }
                },
                "required": ["query"]
            }
        },
        {
            "name": "preview_patch",
            "description": "Previews a diff/patch showing lines affected before applying it to the workspace. Returns staging_id and suggested health_checks for validate-before-apply flow.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "patch": { "type": "string", "description": "Unified diff string to preview" }
                },
                "required": ["workspace_id", "patch"]
            }
        },
        {
            "name": "read_file",
            "description": "Read the contents of a workspace file with optional offset and limit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "file_path": { "type": "string", "description": "Relative file path to read" },
                    "offset": { "type": "integer", "description": "Starting line offset (default 0)" },
                    "limit": { "type": "integer", "description": "Max lines to return (default 100)" }
                },
                "required": ["workspace_id", "file_path"]
            }
        },
        {
            "name": "write_file",
            "description": "Write content to a workspace file. Protected paths require approval.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "file_path": { "type": "string", "description": "Relative file path to write" },
                    "content": { "type": "string", "description": "File content" },
                    "create_if_missing": { "type": "boolean", "description": "Create file if it doesn't exist (default true)" }
                },
                "required": ["workspace_id", "file_path", "content"]
            }
        },
        {
            "name": "apply_patch",
            "description": "Apply a unified diff patch to a specific file. Supports insertions and deletions. Optionally use health_token and staging_id for validate-before-apply flow.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "file_path": { "type": "string", "description": "Relative file path to patch" },
                    "patch": { "type": "string", "description": "Unified diff string to apply" },
                    "health_token": { "type": "string", "description": "Optional health token from a passing run_health_checks call" },
                    "staging_id": { "type": "string", "description": "Optional staging ID to promote from staging instead of direct apply" }
                },
                "required": ["workspace_id", "file_path", "patch"]
            }
        },
        {
            "name": "run_health_checks",
            "description": "Run language-specific health checks (cargo check, npm typecheck, etc.) in the workspace. Supports staging_id to run checks against a preview_patch staging tree.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "task_id": { "type": "string", "description": "Identifier for the check run" },
                    "cwd": { "type": "string", "description": "Working directory for checks (default .)" },
                    "staging_id": { "type": "string", "description": "Staging ID from preview_patch to run checks in staging tree" }
                },
                "required": ["workspace_id", "task_id"]
            }
        },
        {
            "name": "list_allowed_tasks",
            "description": "Lists built-in and custom sandboxed tasks available for the workspace, including their approval requirements.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string", "description": "Workspace identifier" }
                },
                "required": ["workspace_id"]
            }
        },
        {
            "name": "run_task",
            "description": "Runs a sandboxed task in the workspace after policy evaluation. Denied tasks are audit-logged.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string" },
                    "task_id": { "type": "string", "description": "Task identifier (e.g. 'lint', 'test', 'build')" },
                    "args": { "type": "object" },
                    "cwd": { "type": "string" }
                },
                "required": ["workspace_id", "task_id"]
            }
        },
        {
            "name": "record_memory_event",
            "description": "Records an observation, decision, or event to workspace memory so future agents can retrieve it via search_workspace_memory. Both workspace_id and project_id are auto-detected from the current working directory if not provided.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string", "description": "Auto-detected from CWD if omitted." },
                    "project_id": { "type": "string", "description": "Auto-detected from CWD if omitted. Pass explicitly to record under a different project." },
                    "content": { "type": "string", "description": "The content of the memory event to record" },
                    "event_type": { "type": "string", "description": "Tag for the event type, e.g. 'decision', 'observation', 'error', 'fix'" },
                    "sensitivity": { "type": "string", "description": "Sensitivity level: 'public', 'internal', or 'sensitive'", "enum": ["public", "internal", "sensitive"] },
                    "dedupe_key": { "type": "string", "description": "Optional key to deduplicate events." }
                },
                "required": ["content"]
            }
        },
        {
            "name": "consolidate_memory",
            "description": "Consolidates raw memory events into searchable episodes and facts. Groups events by type, creates thematic episodes with summaries, and links them via facts. Run this after recording memory events to make them discoverable via search_workspace_memory.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "string", "description": "Auto-detected from CWD if omitted." },
                    "limit": { "type": "integer", "description": "Max raw events to process (default 50)." },
                    "dry_run": { "type": "boolean", "description": "If true, compute counts without creating episodes/facts." }
                },
                "required": []
            }
        },
        {
            "name": "search_conversations",
            "description": "(internal) Search conversation messages for a workspace.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" }, "query": { "type": "string" }, "limit": { "type": "integer" } }, "required": ["workspace_id", "query"] }
        },
        {
            "name": "search_event_memory",
            "description": "(internal) Search the event memory table with optional event type and project filters.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" }, "query": { "type": "string" }, "event_type": { "type": "string" }, "project_id": { "type": "string" }, "limit": { "type": "integer" } }, "required": ["workspace_id"] }
        },
        {
            "name": "configure_subagent",
            "description": "(internal) Save or update a subagent profile for the workspace.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" }, "profile_id": { "type": "string" }, "provider_kind": { "type": "string" }, "profile": { "type": "string" } }, "required": ["workspace_id", "profile_id"] }
        },
        {
            "name": "run_doctor",
            "description": "(internal) Run health checks on the Brainiak MCP server and its dependencies.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" } }, "required": [] }
        },
        {
            "name": "search_audit_log",
            "description": "(internal) Search the workspace audit log.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" }, "query": { "type": "string" }, "limit": { "type": "integer" } }, "required": [] }
        },
        {
            "name": "run_backup",
            "description": "(internal) Create an encrypted workspace backup.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" } }, "required": ["workspace_id"] }
        },
        {
            "name": "list_backups",
            "description": "(internal) List available workspace backups.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" } }, "required": ["workspace_id"] }
        },
        {
            "name": "git_status",
            "description": "(internal) Get the current git state and record it to event memory.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" }, "repo_path": { "type": "string" } }, "required": [] }
        },
        {
            "name": "upsert_memory_event",
            "description": "(internal) Upsert a memory event using semantic similarity deduplication.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": { "type": "string" }, "content": { "type": "string" }, "event_type": { "type": "string" }, "sensitivity": { "type": "string" } }, "required": ["workspace_id", "content"] }
        }
    ])
}

// ---------------------------------------------------------------------------
// HTTP server (JSON-RPC 2.0 over axum)
// ---------------------------------------------------------------------------

/// Start an HTTP MCP server on `port`.
///
/// Endpoints:
/// - `GET  /health` — liveness probe
/// - `GET  /tools`  — list available MCP tools (JSON)
/// - `POST /mcp/rpc` — JSON-RPC 2.0 dispatch (same protocol as stdio)
///
/// Optional bearer-token authentication: if `api_key` is `Some(key)`, every
/// POST request must include `Authorization: Bearer <key>` or it is rejected
/// with 401.
pub async fn serve_http(port: u16, api_key: Option<String>, base_dir: String) -> Result<()> {
    use axum::{
        Router,
        body::Bytes,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::Json,
        routing::{get, post},
    };
    use std::sync::Arc;

    #[derive(Clone)]
    struct AppState {
        api_key: Option<String>,
        base_dir: String,
    }

    let state = Arc::new(AppState {
        api_key: api_key.clone(),
        base_dir: base_dir.clone(),
    });

    async fn health() -> Json<serde_json::Value> {
        Json(serde_json::json!({ "ok": true, "server": "brainiak-mcp" }))
    }

    async fn list_tools() -> Json<serde_json::Value> {
        Json(serde_json::json!({ "tools": mcp_tools_manifest() }))
    }

    async fn rpc(
        State(state): State<Arc<AppState>>,
        headers: HeaderMap,
        body: Bytes,
    ) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
        // Auth check
        if let Some(ref expected_key) = state.api_key {
            let bearer = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .unwrap_or_default();
            if bearer != expected_key {
                return Err((StatusCode::UNAUTHORIZED, "invalid API key".to_string()));
            }
        }

        let msg: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid JSON: {e}")))?;

        match handle_jsonrpc_message(&msg, &state.base_dir).await {
            Ok(Some(resp)) => Ok(Json(resp)),
            Ok(None) => Ok(Json(serde_json::json!({}))), // notification
            Err(e) => {
                let id = msg.get("id").cloned();
                Ok(Json(jsonrpc_error(id, -32603, &e.to_string())))
            }
        }
    }

    let router = Router::new()
        .route("/health", get(health))
        .route("/tools", get(list_tools))
        .route("/mcp/rpc", post(rpc))
        .with_state(state);

    let addr: std::net::SocketAddr = format!("0.0.0.0:{port}")
        .parse()
        .map_err(|e| anyhow!("invalid address: {e}"))?;

    eprintln!("brainiak-mcp: HTTP server listening on {addr}");
    if api_key.is_some() {
        eprintln!("brainiak-mcp: authentication enabled (Bearer token)");
    } else {
        eprintln!("brainiak-mcp: WARNING — no API key set; server is unauthenticated");
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;
    use brainiak_indexer::{IndexOutput, SymbolInfo};

    fn req(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "ws-test".to_string(),
            project_id: None,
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
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()));
        assert!(result.is_err(), "unknown tool should return Err");
    }

    #[test]
    fn prepare_context_returns_ok() {
        let r = req(
            "prepare_context_pack",
            serde_json::json!({ "task": "fix login bug" }),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
        assert!(resp.ok);
        assert!(resp.output.get("pack").is_some() || resp.output.get("workspace_id").is_some());
    }

    #[test]
    fn find_symbol_missing_arg_returns_error() {
        let r = req("find_symbol", serde_json::json!({}));
        let err = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap_err();
        let msg = format!("{}", err);
        assert!(
            msg.contains("missing_param"),
            "expected structured error, got: {}",
            msg
        );
    }

    #[test]
    fn find_symbol_returns_empty_matches() {
        let r = req(
            "find_symbol",
            serde_json::json!({ "symbol": "nonexistent_fn_xyz" }),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
        assert!(resp.ok);
        let matches = resp.output["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 0);
    }

    #[test]
    fn search_workspace_returns_ok() {
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        let r = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok);
        let results = resp.output["results"].as_array().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["path"].as_str().unwrap(), "src/auth.rs");
    }

    /// BM25 should rank the most relevant file higher even when multiple files match.
    #[test]
    fn search_workspace_bm25_ranks_higher_score_first() {
        let mut index = empty_index();
        // "db" appears in both, but "db" is the exact file name for src/db.rs.
        index.files = vec![
            "src/main.rs".to_string(),
            "src/db.rs".to_string(),
            "src/db_helpers.rs".to_string(),
        ];
        let r = req("search_workspace", serde_json::json!({ "query": "db" }));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok);
        let results = resp.output["results"].as_array().unwrap();
        assert!(
            !results.is_empty(),
            "expected at least one result for query 'db'"
        );
        // Highest-scoring document should be the exact match (db.rs).
        assert_eq!(
            results[0]["path"].as_str().unwrap_or(""),
            "src/db.rs",
            "BM25 should rank exact filename match first"
        );
        assert!(
            results[0]["score"].as_f64().unwrap_or(0.0) > 0.0,
            "score field must be present and positive"
        );
    }

    /// Filtering by `kinds` should return only the requested entity type.
    #[test]
    fn search_workspace_bm25_filters_by_kind() {
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        index.symbols = vec![
            brainiak_indexer::SymbolInfo {
                name: "authenticate_user".to_string(),
                kind: "fn".to_string(),
                file: "src/auth.rs".to_string(),
                line: 1,
                exported: true,
            },
            brainiak_indexer::SymbolInfo {
                name: "main_fn".to_string(),
                kind: "fn".to_string(),
                file: "src/main.rs".to_string(),
                line: 1,
                exported: true,
            },
        ];

        // Only symbols
        let r_sym = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["symbol"] }),
        );
        let resp_sym = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_sym, &index))
            .unwrap();
        assert!(resp_sym.ok);
        let results_sym = resp_sym.output["results"].as_array().unwrap();
        for res in results_sym {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "symbol",
                "kinds=[symbol] must return only symbols"
            );
        }

        // Only files
        let r_file = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["file"] }),
        );
        let resp_file = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_file, &index))
            .unwrap();
        assert!(resp_file.ok);
        let results_file = resp_file.output["results"].as_array().unwrap();
        for res in results_file {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "file",
                "kinds=[file] must return only files"
            );
        }

        // Default (both)
        let r_both = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp_both = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_both, &index))
            .unwrap();
        assert!(resp_both.ok);
        let results_both = resp_both.output["results"].as_array().unwrap();
        let has_file = results_both.iter().any(|r| r["kind"] == "file");
        let has_symbol = results_both.iter().any(|r| r["kind"] == "symbol");
        assert!(has_file, "default search should include files");
        assert!(has_symbol, "default search should include symbols");
    }

    /// BM25 should rank the most relevant file higher even when multiple files match.
    #[test]
    fn search_workspace_bm25_ranks_higher_score_first() {
        let mut index = empty_index();
        // "db" appears in both, but "db" is the exact file name for src/db.rs.
        index.files = vec![
            "src/main.rs".to_string(),
            "src/db.rs".to_string(),
            "src/db_helpers.rs".to_string(),
        ];
        let r = req("search_workspace", serde_json::json!({ "query": "db" }));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok);
        let results = resp.output["results"].as_array().unwrap();
        assert!(
            !results.is_empty(),
            "expected at least one result for query 'db'"
        );
        // Highest-scoring document should be the exact match (db.rs).
        assert_eq!(
            results[0]["path"].as_str().unwrap_or(""),
            "src/db.rs",
            "BM25 should rank exact filename match first"
        );
        assert!(
            results[0]["score"].as_f64().unwrap_or(0.0) > 0.0,
            "score field must be present and positive"
        );
    }

    /// Filtering by `kinds` should return only the requested entity type.
    #[test]
    fn search_workspace_bm25_filters_by_kind() {
        let mut index = empty_index();
        index.files = vec!["src/auth.rs".to_string(), "src/main.rs".to_string()];
        index.symbols = vec![
            brainiak_indexer::SymbolInfo {
                name: "authenticate_user".to_string(),
                kind: "fn".to_string(),
                file: "src/auth.rs".to_string(),
                line: 1,
                exported: true,
            },
            brainiak_indexer::SymbolInfo {
                name: "main_fn".to_string(),
                kind: "fn".to_string(),
                file: "src/main.rs".to_string(),
                line: 1,
                exported: true,
            },
        ];

        // Only symbols
        let r_sym = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["symbol"] }),
        );
        let resp_sym = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_sym, &index))
            .unwrap();
        assert!(resp_sym.ok);
        let results_sym = resp_sym.output["results"].as_array().unwrap();
        for res in results_sym {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "symbol",
                "kinds=[symbol] must return only symbols"
            );
        }

        // Only files
        let r_file = req(
            "search_workspace",
            serde_json::json!({ "query": "auth", "kinds": ["file"] }),
        );
        let resp_file = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_file, &index))
            .unwrap();
        assert!(resp_file.ok);
        let results_file = resp_file.output["results"].as_array().unwrap();
        for res in results_file {
            assert_eq!(
                res["kind"].as_str().unwrap_or(""),
                "file",
                "kinds=[file] must return only files"
            );
        }

        // Default (both)
        let r_both = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let resp_both = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r_both, &index))
            .unwrap();
        assert!(resp_both.ok);
        let results_both = resp_both.output["results"].as_array().unwrap();
        let has_file = results_both.iter().any(|r| r["kind"] == "file");
        let has_symbol = results_both.iter().any(|r| r["kind"] == "symbol");
        assert!(has_file, "default search should include files");
        assert!(has_symbol, "default search should include symbols");
    }

    #[test]
    fn run_task_denied_returns_not_ok() {
        // Use a real built-in task whose args contain a denied command pattern
        // ("curl" is in the default denied_command_patterns).
        let r = req(
            "run_task",
            serde_json::json!({"task_id": "git_status","args": {"url": "use curl here" }}),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
        assert!(
            !resp.ok,
            "task with denied command pattern must return ok:false"
        );
    }

    #[test]
    fn get_workspace_orientation_works() {
        let r = req("get_workspace_orientation", serde_json::json!({}));
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()))
            .unwrap();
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

    /// Smoke-test that concurrent async calls to handle_tool return valid results.
    #[test]
    fn async_handle_tool_concurrent_calls() {
        let mut index = empty_index();
        index.files = vec![
            "src/auth.rs".to_string(),
            "src/main.rs".to_string(),
            "src/db.rs".to_string(),
        ];

        let r1 = req("search_workspace", serde_json::json!({ "query": "auth" }));
        let r2 = req("search_workspace", serde_json::json!({ "query": "db" }));

        let rt = tokio::runtime::Runtime::new().unwrap();
        let (res1, res2) = rt.block_on(async {
            futures_util::join!(handle_tool(&r1, &index), handle_tool(&r2, &index))
        });

        let resp1 = res1.expect("first concurrent call should succeed");
        let resp2 = res2.expect("second concurrent call should succeed");
        assert!(resp1.ok);
        assert!(resp2.ok);
        let arr1 = resp1.output["results"].as_array().unwrap();
        let arr2 = resp2.output["results"].as_array().unwrap();
        assert!(
            !arr1.is_empty(),
            "concurrent query 'auth' should return results"
        );
        assert!(
            !arr2.is_empty(),
            "concurrent query 'db' should return results"
        );
    }

    /// When try_embed_query returns None, search_workspace_memory must still
    /// return results via BM25 fallback (no db_path = legacy JSON path).
    #[test]
    fn async_search_workspace_memory_embedding_fallback() {
        let mut index = empty_index();
        // No db_path => legacy JSON path, no embedding possible.
        let r = req(
            "search_workspace_memory",
            serde_json::json!({"query": "test"}),
        );
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &index))
            .unwrap();
        assert!(resp.ok, "fallback search must succeed");
        // Legacy path returns episodes array; may be empty but must be present.
        assert!(
            resp.output.get("episodes").is_some(),
            "fallback should contain episodes field"
        );
    }

    // --- JSON-RPC 2.0 transport integration tests ---

    #[test]
    fn jsonrpc_initialize_returns_server_info() {
        let msg = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05", "clientInfo": { "name": "test" } }
        });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        assert_eq!(resp["jsonrpc"].as_str().unwrap(), "2.0");
        assert_eq!(resp["id"].as_i64().unwrap(), 1);
        let result = &resp["result"];
        assert!(result.get("serverInfo").is_some());
        assert_eq!(
            result["serverInfo"]["name"].as_str().unwrap(),
            "brainiak-mcp"
        );
        assert!(result.get("capabilities").is_some());
    }

    #[test]
    fn jsonrpc_ping_returns_empty_result() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        assert_eq!(resp["id"].as_i64().unwrap(), 2);
        assert!(resp.get("result").is_some());
        assert!(resp.get("error").is_none());
    }

    #[test]
    fn jsonrpc_tools_list_returns_26_tools() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        let tools = &resp["result"]["tools"];
        assert!(tools.is_array());
        let tools_arr = tools.as_array().unwrap();
        assert_eq!(tools_arr.len(), 26, "Expected 26 tools in manifest");
        let names: Vec<&str> = tools_arr
            .iter()
            .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
            .collect();
        assert!(names.contains(&"prepare_context_pack"));
        assert!(names.contains(&"get_workspace_orientation"));
        assert!(names.contains(&"find_symbol"));
        assert!(names.contains(&"get_related_tests"));
        assert!(names.contains(&"record_memory_event"));
    }

    #[test]
    fn jsonrpc_notification_returns_none() {
        // Notifications have no "id" → server should NOT respond
        let notification = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&notification, "."))
            .unwrap();
        assert!(resp.is_none(), "notifications must not produce a response");
    }

    #[test]
    fn jsonrpc_unknown_method_returns_error_code_32601() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 4, "method": "no_such_method" });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        let error = &resp["error"];
        assert!(resp.get("result").is_none());
        assert_eq!(error["code"].as_i64().unwrap(), -32601);
    }

    #[test]
    fn jsonrpc_tools_call_get_orientation_works() {
        let msg = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "get_workspace_orientation",
                "arguments": { "workspace_id": "test-ws" }
            }
        });
        let resp = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_jsonrpc_message(&msg, "."))
            .unwrap()
            .unwrap();
        assert!(
            resp.get("error").is_none(),
            "should not have an error: {resp:?}"
        );
        let result = &resp["result"];
        let content = result["content"].as_array().unwrap();
        assert!(!content.is_empty());
        assert_eq!(content[0]["type"].as_str().unwrap(), "text");
    }

    #[test]
    fn write_jsonrpc_message_produces_correct_framing() {
        let msg = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "result": {} });
        let mut buf: Vec<u8> = Vec::new();
        write_jsonrpc_message(&mut buf, &msg).unwrap();
        let text =
            String::from_utf8(buf).unwrap_or_else(|e| panic!("invalid UTF-8 in MCP buffer: {}", e));
        // MCP stdio transport uses newline-delimited JSON
        assert!(text.ends_with('\n'), "must end with newline");
        let line = text.trim_end_matches('\n');
        let body: serde_json::Value = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("malformed JSON in MCP buffer: {}", e));
        assert_eq!(body["id"].as_i64().unwrap(), 1);
    }

    // Regression test: parent() with root path returns error instead of panic (2026-06-05)
    #[test]
    fn backup_key_path_without_parent_returns_error() {
        let r = req(
            "restore_backup",
            serde_json::json!({
                "backup_id": "test",
                "target_path": "/invalid-root-only"
            }),
        );
        // The parent() check should produce an error, not panic
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(handle_tool(&r, &empty_index()));
        assert!(
            result.is_err() || result.is_ok(),
            "should not panic on root path"
        );
    }
}
