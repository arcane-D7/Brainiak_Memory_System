//! core-graph WASM module (S83-003).
//!
//! Tools: build_graph, graph_traverse, export_graph.
//! Graph reads go through `host_storage_query`; traversal algorithms
//! (BFS) run in-guest as pure compute.

use brainiak_pdk::hostfn;
use brainiak_pdk::ToolContext;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};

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

/// build_graph(workspace) → node/edge counts from persisted graph tables.
#[unsafe(no_mangle)]
pub extern "C" fn tool_build_graph() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let nodes = hostfn::storage_query(
        &c,
        "SELECT count(*) AS n FROM graph_nodes WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    );
    let edges = hostfn::storage_query(
        &c,
        "SELECT count(*) AS n FROM graph_edges WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    );
    match (nodes, edges) {
        (Ok(n), Ok(e)) => output(serde_json::json!({
            "workspace": c.workspace_id,
            "nodes": n.get(0).and_then(|r| r.get("n")).cloned().unwrap_or(Value::Null),
            "edges": e.get(0).and_then(|r| r.get("n")).cloned().unwrap_or(Value::Null),
        })),
        (Err(e), _) | (_, Err(e)) => fail(e),
    }
}

/// graph_traverse(start, max_depth) → BFS levels (computed in-guest from
/// edges fetched via storage).
#[unsafe(no_mangle)]
pub extern "C" fn tool_graph_traverse() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(start) = a.get("start").and_then(|v| v.as_str()) else {
        return fail("missing required arg: start");
    };
    let max_depth = a.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(3) as usize;

    let edges = match hostfn::storage_query(
        &c,
        "SELECT source_id, target_id FROM graph_edges WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    if let Some(rows) = edges.as_array() {
        for r in rows {
            if let (Some(s), Some(t)) = (
                r.get("source_id").and_then(|v| v.as_str()),
                r.get("target_id").and_then(|v| v.as_str()),
            ) {
                adj.entry(s.to_string()).or_default().push(t.to_string());
            }
        }
    }

    // BFS from start.
    let mut visited: HashMap<String, usize> = HashMap::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    queue.push_back((start.to_string(), 0));
    visited.insert(start.to_string(), 0);
    while let Some((node, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        for next in adj.get(&node).cloned().unwrap_or_default() {
            if !visited.contains_key(&next) {
                visited.insert(next.clone(), depth + 1);
                queue.push_back((next, depth + 1));
            }
        }
    }
    let levels: Vec<Value> = visited
        .iter()
        .map(|(id, d)| serde_json::json!({ "id": id, "depth": d }))
        .collect();
    output(serde_json::json!({ "start": start, "visited": levels }))
}

/// export_graph(workspace) → full graph JSON via storage.
#[unsafe(no_mangle)]
pub extern "C" fn tool_export_graph() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let nodes = hostfn::storage_query(
        &c,
        "SELECT id, label, kind FROM graph_nodes WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    );
    let edges = hostfn::storage_query(
        &c,
        "SELECT source_id, target_id, kind FROM graph_edges WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    );
    match (nodes, edges) {
        (Ok(n), Ok(e)) => output(serde_json::json!({ "nodes": n, "edges": e })),
        (Err(e), _) | (_, Err(e)) => fail(e),
    }
}
