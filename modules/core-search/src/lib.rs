//! core-search WASM module (S83-002).
//!
//! Tools: search_workspace (BM25), search_workspace_memory,
//! search_global_knowledge, search_symbols. Index access goes through
//! `host_storage_query` (parameterized, read-only) — the guest never opens
//! the database. BM25 scoring runs in-guest (pure compute).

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

/// Simple BM25-style scoring over (id, text) rows fetched from storage.
/// k1=1.2, b=0.75 — matches the host-side ranking constants.
fn bm25_rank(query: &str, docs: &[(String, String)]) -> Vec<(String, f64)> {
    let k1 = 1.2;
    let b = 0.75;
    let terms: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let n = docs.len().max(1) as f64;
    let avgdl = docs.iter().map(|(_, t)| t.len()).sum::<usize>().max(1) as f64 / n;

    let mut scored: Vec<(String, f64)> = docs
        .iter()
        .map(|(id, text)| {
            let tl = text.to_lowercase();
            let d = text.len() as f64;
            let mut score = 0.0;
            for term in &terms {
                let tf = tl.matches(term).count() as f64;
                if tf > 0.0 {
                    let df = docs
                        .iter()
                        .filter(|(_, t)| t.to_lowercase().contains(term))
                        .count()
                        .max(1) as f64;
                    let idf = ((n - df + 0.5) / (df + 0.5)).max(0.0).ln() + 1.0;
                    score += idf * (tf * (k1 + 1.0)) / (tf + k1 * (1.0 - b + b * d / avgdl));
                }
            }
            (id.clone(), score)
        })
        .filter(|(_, s)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored
}

fn search(
    c: &ToolContext,
    query: &str,
    scope_sql: &str,
    params: &[Value],
) -> Result<Value, brainiak_pdk::hostfn::HostCallError> {
    let rows = hostfn::storage_query(c, scope_sql, params)?;
    let docs: Vec<(String, String)> = rows
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|r| {
                    Some((
                        r.get("id")?.as_str()?.to_string(),
                        r.get("text")?.as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let ranked = bm25_rank(query, &docs);
    let results: Vec<Value> = ranked
        .into_iter()
        .take(50)
        .map(|(id, score)| serde_json::json!({ "id": id, "score": score }))
        .collect();
    Ok(serde_json::json!({ "results": results }))
}

/// search_workspace(query) → BM25 over workspace files.
#[unsafe(no_mangle)]
pub extern "C" fn tool_search_workspace() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(query) = a.get("query").and_then(|v| v.as_str()) else {
        return fail("missing required arg: query");
    };
    match search(
        &c,
        query,
        "SELECT path AS id, path || ' ' || language AS text FROM index_files WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(v),
        Err(e) => fail(e),
    }
}

/// search_workspace_memory(query) → BM25 over episodes + facts.
#[unsafe(no_mangle)]
pub extern "C" fn tool_search_workspace_memory() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(query) = a.get("query").and_then(|v| v.as_str()) else {
        return fail("missing required arg: query");
    };
    match search(
        &c,
        query,
        "SELECT id, title || ' ' || summary AS text FROM episodes WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(v),
        Err(e) => fail(e),
    }
}

/// search_global_knowledge(query) → BM25 across all workspaces.
#[unsafe(no_mangle)]
pub extern "C" fn tool_search_global_knowledge() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(query) = a.get("query").and_then(|v| v.as_str()) else {
        return fail("missing required arg: query");
    };
    match search(
        &c,
        query,
        "SELECT id, title || ' ' || summary AS text FROM episodes",
        &[],
    ) {
        Ok(v) => output(v),
        Err(e) => fail(e),
    }
}

/// search_symbols(query) → BM25 over the symbol index.
#[unsafe(no_mangle)]
pub extern "C" fn tool_search_symbols() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(query) = a.get("query").and_then(|v| v.as_str()) else {
        return fail("missing required arg: query");
    };
    match search(
        &c,
        query,
        "SELECT name AS id, name || ' ' || kind AS text FROM symbols WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(v),
        Err(e) => fail(e),
    }
}
