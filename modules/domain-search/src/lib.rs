//! domain-search WASM module (S83-005).
//!
//! Tools: search.hybrid, search.files.
//! Hybrid scoring 0.6 * keyword + 0.4 * semantic (deterministic).

use brainiak_pdk::hostfn;
use brainiak_pdk::ToolContext;
use serde_json::Value;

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

fn hybrid(keyword: f64, semantic: f64) -> f64 {
    0.6 * keyword + 0.4 * semantic
}

/// search.hybrid(query) → combined keyword+semantic ranking.
#[unsafe(no_mangle)]
pub extern "C" fn tool_search_hybrid() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(query) = a.get("query").and_then(|v| v.as_str()) else {
        return fail("missing required arg: query");
    };
    let rows = match hostfn::storage_query(
        &c,
        "SELECT id, keyword, semantic FROM search_index WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut scored: Vec<(String, f64)> = rows
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|r| {
                    let id = r.get("id")?.as_str()?.to_string();
                    let kw = r.get("keyword").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let sem = r.get("semantic").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    Some((id, hybrid(kw, sem)))
                })
                .collect()
        })
        .unwrap_or_default();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    let results: Vec<Value> = scored
        .into_iter()
        .take(50)
        .map(|(id, score)| serde_json::json!({ "id": id, "score": score }))
        .collect();
    output(serde_json::json!({ "query": query, "results": results }))
}

/// search.files(pattern) → filename glob over the file index.
#[unsafe(no_mangle)]
pub extern "C" fn tool_search_files() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(pattern) = a.get("pattern").and_then(|v| v.as_str()) else {
        return fail("missing required arg: pattern");
    };
    let rows = match hostfn::storage_query(
        &c,
        "SELECT path FROM index_files WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    // Substring glob (deterministic, sorted).
    let mut hits: Vec<String> = rows
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r.get("path").and_then(|v| v.as_str()))
                .filter(|p| p.contains(pattern))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    hits.sort();
    output(serde_json::json!({ "pattern": pattern, "files": hits }))
}
