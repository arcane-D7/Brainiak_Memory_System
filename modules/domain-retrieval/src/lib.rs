//! domain-retrieval WASM module (S83-005).
//!
//! Tools: retrieval.query, retrieval.rerank.
//! Ranking is deterministic: same inputs → same outputs (S83-005 parity).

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

/// Deterministic hybrid score: 0.7 * bm25 + 0.3 * vector_cosine.
fn hybrid_score(bm25: f64, cosine: f64) -> f64 {
    0.7 * bm25 + 0.3 * cosine
}

/// retrieval.query(query, top_k) → ranked candidates from storage vectors.
#[unsafe(no_mangle)]
pub extern "C" fn tool_retrieval_query() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(query) = a.get("query").and_then(|v| v.as_str()) else {
        return fail("missing required arg: query");
    };
    let top_k = a.get("top_k").and_then(|v| v.as_u64()).unwrap_or(10) as usize;

    let rows = match hostfn::storage_query(
        &c,
        "SELECT id, bm25, cosine FROM retrieval_index WHERE workspace_id = ?1",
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
                    let bm25 = r.get("bm25").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let cosine = r.get("cosine").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    Some((id, hybrid_score(bm25, cosine)))
                })
                .collect()
        })
        .unwrap_or_default();
    // Deterministic tie-break: score desc, then id asc.
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    let results: Vec<Value> = scored
        .into_iter()
        .take(top_k)
        .map(|(id, score)| serde_json::json!({ "id": id, "score": score }))
        .collect();
    output(serde_json::json!({ "query": query, "results": results }))
}

/// retrieval.rerank(candidates) → deterministic rerank in-guest.
#[unsafe(no_mangle)]
pub extern "C" fn tool_retrieval_rerank() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let _c = ctx(&req);
    let a = args(&req);
    let Some(candidates) = a.get("candidates").and_then(|v| v.as_array()) else {
        return fail("missing required arg: candidates");
    };
    let mut scored: Vec<(String, f64)> = candidates
        .iter()
        .filter_map(|c| {
            let id = c.get("id")?.as_str()?.to_string();
            let bm25 = c.get("bm25").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let cosine = c.get("cosine").and_then(|v| v.as_f64()).unwrap_or(0.0);
            Some((id, hybrid_score(bm25, cosine)))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    let results: Vec<Value> = scored
        .into_iter()
        .map(|(id, score)| serde_json::json!({ "id": id, "score": score }))
        .collect();
    output(serde_json::json!({ "results": results }))
}
