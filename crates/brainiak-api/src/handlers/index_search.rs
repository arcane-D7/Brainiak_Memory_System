//! index_search handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Workspace index search
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct IndexSearchQuery {
    workspace: String,
    q: String,
    #[serde(default = "default_index_search_limit")]
    limit: usize,
}

pub(crate) fn default_index_search_limit() -> usize {
    20
}

pub(crate) fn load_workspace_index(
    state: &SharedState,
    workspace_id: &str,
) -> Result<brainiak_indexer::IndexOutput> {
    brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), workspace_id)
        .map(|manager| (*manager.snapshot().index).clone())
        .map_err(|error| anyhow::anyhow!(error.to_string()))
}

pub(crate) async fn search_workspace_symbols(
    State(state): State<SharedState>,
    Query(q): Query<IndexSearchQuery>,
) -> ApiResult<Value> {
    let index = load_workspace_index(&state, &q.workspace)?;
    let matches: Vec<Value> = brainiak_indexer::find_symbol(&index, &q.q)
        .into_iter()
        .take(q.limit)
        .map(|symbol| {
            json!({
                "kind": "symbol",
                "name": symbol.name,
                "file": symbol.file,
                "line": symbol.line,
                "symbol_kind": symbol.kind,
                "exported": symbol.exported,
            })
        })
        .collect();
    Ok(Json(json!({ "matches": matches, "count": matches.len() })))
}

pub(crate) async fn search_workspace_files(
    State(state): State<SharedState>,
    Query(q): Query<IndexSearchQuery>,
) -> ApiResult<Value> {
    let index = load_workspace_index(&state, &q.workspace)?;
    let files: Vec<String> = brainiak_indexer::find_files_by_intent(&index, &q.q, q.limit)
        .into_iter()
        .map(|file| file.path)
        .collect();
    Ok(Json(json!({ "files": files, "count": files.len() })))
}
