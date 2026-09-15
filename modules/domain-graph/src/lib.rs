//! domain-graph WASM module (S83-005).
//!
//! Tools: graph.build, graph.god_nodes.
//! God-node detection (degree centrality) in-guest; graph tables via storage.

use brainiak_pdk::hostfn;
use brainiak_pdk::ToolContext;
use serde_json::Value;
use std::collections::HashMap;

fn args(request: &Value) -> Value {
    request.get("args").cloned().unwrap_or_default()
}

fn ctx(request: &Value) -> ToolContext {
    ToolContext::from_request(request)
}

fn output(v: Value) -> i32 {
    let out = brainiak_pdk::ToolOutput::success(v);
    extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
}

fn fail(e: impl std::fmt::Display) -> i32 {
    let out = brainiak_pdk::ToolOutput::failure(&e.to_string());
    extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
}

/// graph.build(workspace) → node/edge inventory for the domain engine.
#[unsafe(no_mangle)]
pub extern "C" fn tool_graph_build() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let nodes = hostfn::storage_query(
        &c,
        "SELECT id, label FROM graph_nodes WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    );
    let edges = hostfn::storage_query(
        &c,
        "SELECT source_id, target_id FROM graph_edges WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    );
    match (nodes, edges) {
        (Ok(n), Ok(e)) => {
            let nc = n.as_array().map(|a| a.len()).unwrap_or(0);
            let ec = e.as_array().map(|a| a.len()).unwrap_or(0);
            output(serde_json::json!({
                "workspace": c.workspace_id, "nodes": nc, "edges": ec,
            }))
        }
        (Err(e), _) | (_, Err(e)) => fail(e),
    }
}

/// graph.god_nodes(limit) → degree-centrality ranking (deterministic:
/// degree desc, then id asc).
#[unsafe(no_mangle)]
pub extern "C" fn tool_graph_god_nodes() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let limit = a.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;

    let edges = match hostfn::storage_query(
        &c,
        "SELECT source_id, target_id FROM graph_edges WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut degree: HashMap<String, usize> = HashMap::new();
    if let Some(rows) = edges.as_array() {
        for r in rows {
            for key in ["source_id", "target_id"] {
                if let Some(id) = r.get(key).and_then(|v| v.as_str()) {
                    *degree.entry(id.to_string()).or_insert(0) += 1;
                }
            }
        }
    }
    let mut ranked: Vec<(String, usize)> = degree.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let gods: Vec<Value> = ranked
        .into_iter()
        .take(limit)
        .map(|(id, degree)| serde_json::json!({ "id": id, "degree": degree }))
        .collect();
    output(serde_json::json!({ "gods": gods }))
}
