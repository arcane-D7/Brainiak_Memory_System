//! graph handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Graph
// ---------------------------------------------------------------------------

pub(crate) async fn get_graph(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    // Serve the cached payload when present — serializing 10k+ nodes/edges is
    // the dominant cost of this endpoint, and the cache is invalidated by
    // `invalidate_graph_cache` whenever the graph tables change.
    if let Some(cached) = state
        .graph_cache
        .lock()
        .ok()
        .and_then(|cache| cache.get(&id).cloned())
    {
        return Ok(Json(cached.body));
    }

    let storage = state.get_storage()?;
    let nodes = storage.query_graph_nodes(&id, None)?;
    let edges = storage.query_graph_edges(&id, None)?;

    // O(N + E) edge-count via a hash map — the previous `edges.iter().filter`
    // inside the node loop was O(N × E) (~1.5 billion comparisons at 42k
    // nodes / 35k edges), which alone made this endpoint take minutes.
    let mut degree: HashMap<&str, usize> = HashMap::with_capacity(nodes.len());
    for edge in &edges {
        *degree.entry(edge.source_id.as_str()).or_insert(0) += 1;
    }

    let nodes_json: Vec<Value> = nodes
        .iter()
        .map(|n| {
            json!({
                "id": n.id,
                "label": n.label,
                "kind": n.kind,
                "path": n.path,
                "edge_count": degree.get(n.id.as_str()).copied().unwrap_or(0),
            })
        })
        .collect();
    let edges_json: Vec<Value> = edges
        .iter()
        .map(|e| {
            json!({
                "from": e.source_id,
                "to": e.target_id,
                "kind": e.kind,
                "weight": e.weight,
            })
        })
        .collect();
    let body = serde_json::json!({
        "workspace_id": id,
        "nodes": nodes_json,
        "edges": edges_json,
    });

    if let Ok(mut cache) = state.graph_cache.lock() {
        let generation = cache.get(&id).map(|c| c.generation).unwrap_or(0) + 1;
        cache.insert(
            id.clone(),
            CachedGraph {
                generation,
                body: body.clone(),
            },
        );
    }

    Ok(Json(body))
}

/// Drop the cached graph payload for a workspace (or all of them when `id` is
/// `None`). Called after graph rebuilds so the dashboard never serves a stale
/// graph.
pub fn invalidate_graph_cache(state: &SharedState, id: Option<&str>) {
    if let Ok(mut cache) = state.graph_cache.lock() {
        match id {
            Some(id) => {
                cache.remove(id);
            }
            None => cache.clear(),
        }
    }
}
