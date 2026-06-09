use serde::{Deserialize, Serialize};

/// Error returned when multiple projects exist but no `project_id` was given.
///
/// The `available_projects` list lets callers retry with an explicit choice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbiguityError {
    pub error: String,
    pub available_projects: Vec<serde_json::Value>,
}

/// Resolve the effective `project_id` for a tool call.
///
/// - If the caller supplied a `project_id`, use it directly.
/// - If the workspace has exactly one project, default to that and return `None`
///   for the ambiguity hint (no error).
/// - If the workspace has multiple projects and no `project_id` was given,
///   return an `AmbiguityError` with the list of available projects so the
///   caller can retry with a specific `project_id`.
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
            let from_cwd =
                crate::utils::detect_project_from_cwd(db_path, workspace_id, explicit_cwd);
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

/// Load (or build) the [`brainiak_indexer::IndexOutput`] for a workspace.
pub fn load_index_for_workspace(
    base_dir: &str,
    workspace_id: &str,
) -> brainiak_indexer::IndexOutput {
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
