//! ops handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Ops — Index rebuild, Graph rebuild, Doctor
// ---------------------------------------------------------------------------

/// Load the live workspace index from the MCP cache (write-path helper).
/// S90-001 wave 2 only converts READ handlers to the storage bridge; this
/// rebuild handler is a WRITE and stays on the in-process indexer crate
/// until S90-002 (service handlers → process dispatch).
fn load_workspace_index_for_ops(
    state: &SharedState,
    workspace_id: &str,
) -> Result<brainiak_indexer::IndexOutput> {
    brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), workspace_id)
        .map(|manager| (*manager.snapshot().index).clone())
        .map_err(|error| anyhow::anyhow!(error.to_string()))
}

pub(crate) async fn ops_rebuild_index(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let workspace_exists = {
        let storage = state.get_storage()?;
        storage.get_workspace(&id)?.is_some()
    };
    if !workspace_exists {
        return Err(ApiError(anyhow::anyhow!("workspace not found: {id}")));
    }
    let manager = brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), &id)
        .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?;
    let engine = {
        let storage = state.get_storage()?;
        AppService::configured_embedding_engine(&storage, &id, None, false)
            .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?
    };
    let job = AppService::rebuild_manager_index_with_engine(&id, &manager, engine, false)
        .await
        .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?;
    let snapshot = manager.snapshot();

    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": id,
        "files": job.files_indexed,
        "symbols": job.symbols_found,
        "revision": manager.status().revision,
        "freshness": manager.status().freshness,
        "embedding_manifest": snapshot.manifest,
    })))
}

pub(crate) async fn ops_index_status(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let manager = brainiak_mcp::cache::get_or_load_manager(&state.base_dir.to_string_lossy(), &id)
        .map_err(|error| ApiError(anyhow::anyhow!(error.to_string())))?;
    let status = manager.status();
    let snapshot = manager.snapshot();
    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": id,
        "files": snapshot.index.files.len(),
        "symbols": snapshot.index.symbols.len(),
        "revision": status.revision,
        "freshness": status.freshness,
        "pending_files": status.pending_files,
        "last_success_unix_ms": status.last_success_unix_ms,
        "stale_reason": status.stale_reason,
        "ann_generation": status.ann_generation,
        "ann_pending": status.ann_pending,
        "ann_ready": status.ann_ready,
        "graph_pending": status.graph_pending,
        "graph_ready": status.graph_ready,
        "graph_error": status.graph_error,
        "embedding_manifest": snapshot.manifest,
    })))
}

pub(crate) async fn ops_rebuild_graph(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let (index, db_path, workspace_id) = {
        let index = load_workspace_index_for_ops(&state, &id)?;
        let db_path = state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned();
        (index, db_path, id.clone())
    };

    let memory = load_graph_db(&db_path, &workspace_id).unwrap_or(brainiak_memory::MemoryGraph {
        raw_events: vec![],
        episodes: vec![],
        facts: vec![],
        themes: vec![],
    });
    let graph = brainiak_graph::build_workspace_graph(&workspace_id, &index, &memory);

    let node_count = graph.nodes.len();
    let edge_count = graph.edges.len();

    // Persist nodes and edges to storage using the same pattern as the CLI.
    {
        let storage = state.get_storage()?;
        let now = Utc::now().to_rfc3339();
        for node in &graph.nodes {
            let stored = brainiak_storage::StoredGraphNode {
                id: node.id.clone(),
                workspace_id: node.workspace_id.clone(),
                kind: format!("{:?}", node.kind).to_lowercase(),
                label: node.label.clone(),
                path: node.path.clone(),
                evidence_level: format!("{:?}", node.evidence_level).to_lowercase(),
                metadata_json: node.metadata.to_string(),
                updated_at: now.clone(),
            };
            storage.upsert_graph_node(&stored).unwrap_or(());
        }
        for edge in &graph.edges {
            let stored = brainiak_storage::StoredGraphEdge {
                id: edge.id.clone(),
                workspace_id: edge.workspace_id.clone(),
                source_id: edge.source_id.clone(),
                target_id: edge.target_id.clone(),
                kind: format!("{:?}", edge.kind).to_lowercase(),
                weight: edge.weight,
                metadata_json: edge.metadata.to_string(),
                created_at: now.clone(),
            };
            storage.upsert_graph_edge(&stored).unwrap_or(());
        }
    }

    invalidate_graph_cache(&state, Some(&workspace_id));

    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": workspace_id,
        "nodes": node_count,
        "edges": edge_count,
    })))
}
