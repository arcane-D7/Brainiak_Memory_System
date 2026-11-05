//! index_search handlers — S90-001 wave 2: read via the storage bridge
//! (trust anchor) instead of linking brainiak_indexer. The index is built
//! and persisted by the core-index module; this handler only reads the
//! cached JSON copy via `Storage::load_workspace_index`.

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

pub(crate) async fn search_workspace_symbols(
    State(state): State<SharedState>,
    Query(q): Query<IndexSearchQuery>,
) -> ApiResult<Value> {
    // S90-001 wave 2: dispatch via storage (trust anchor) instead of brainiak_indexer
    let storage = state.get_storage()?;
    let matches = storage.search_workspace_symbols(&q.workspace, &q.q, q.limit)?;
    let matches_json: Vec<Value> = matches
        .into_iter()
        .map(|sym| {
            json!({
                "kind": "symbol",
                "name": sym.get("name").cloned().unwrap_or_default(),
                "file": sym.get("file").cloned().unwrap_or_default(),
                "line": sym.get("line").cloned().unwrap_or_default(),
                "symbol_kind": sym.get("kind").cloned().unwrap_or_default(),
                "exported": sym.get("exported").cloned().unwrap_or_default(),
            })
        })
        .collect();
    Ok(Json(
        json!({ "matches": matches_json, "count": matches_json.len() }),
    ))
}

pub(crate) async fn search_workspace_files(
    State(state): State<SharedState>,
    Query(q): Query<IndexSearchQuery>,
) -> ApiResult<Value> {
    // S90-001 wave 2: dispatch via storage (trust anchor) instead of brainiak_indexer
    let storage = state.get_storage()?;
    let files = storage.search_workspace_files_by_intent(&q.workspace, &q.q, q.limit)?;
    Ok(Json(json!({ "files": files, "count": files.len() })))
}
