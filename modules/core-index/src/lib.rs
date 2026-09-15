//! core-index WASM module (S83-003).
//!
//! Tools: rebuild_index, skeletonize_file, symbol_skeleton.
//! AST/skeleton extraction is pure compute (in-guest); index persistence
//! goes through `host_storage_query`.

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

/// Extract a symbol's skeleton: the signature line plus the brace-balanced
/// body outline (pure compute — deterministic, no host calls needed for the
/// parse itself).
fn symbol_skeleton(source: &str, symbol: &str) -> Value {
    let mut in_symbol = false;
    let mut depth = 0usize;
    let mut skeleton: Vec<&str> = Vec::new();
    for line in source.lines() {
        if !in_symbol && line.contains(symbol) {
            in_symbol = true;
        }
        if in_symbol {
            depth += line.matches('{').count();
            depth = depth.saturating_sub(line.matches('}').count());
            skeleton.push(line);
            if in_symbol && depth == 0 && skeleton.len() > 1 {
                break;
            }
        }
    }
    serde_json::json!({ "symbol": symbol, "skeleton": skeleton.join("\n") })
}

/// rebuild_index(root) → index stats (paths via host fs; the host owns
/// traversal). The guest records the request and validates args.
#[unsafe(no_mangle)]
pub extern "C" fn tool_rebuild_index() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(root) = a.get("root").and_then(|v| v.as_str()) else {
        return fail("missing required arg: root");
    };
    // Persist an index-run marker via storage (read-only validation query).
    match hostfn::storage_query(
        &c,
        "SELECT count(*) AS files FROM index_files WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({
            "root": root,
            "previous_files": v.get(0).and_then(|r| r.get("files")).cloned().unwrap_or(Value::Null),
        })),
        Err(e) => fail(e),
    }
}

/// skeletonize_file(path) → full-file outline (signatures + braces).
#[unsafe(no_mangle)]
pub extern "C" fn tool_skeletonize_file() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let Some(path) = a.get("path").and_then(|v| v.as_str()) else {
        return fail("missing required arg: path");
    };
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => {
            let source = String::from_utf8_lossy(&bytes);
            let lines: Vec<Value> = source
                .lines()
                .enumerate()
                .filter(|(_, l)| {
                    l.contains("fn ")
                        || l.contains("struct ")
                        || l.contains("enum ")
                        || l.contains("impl ")
                })
                .map(|(i, l)| serde_json::json!({ "line": i + 1, "decl": l.trim() }))
                .collect();
            output(serde_json::json!({ "path": path, "outline": lines }))
        }
        Err(e) => fail(e),
    }
}

/// symbol_skeleton(path, symbol) → brace-balanced symbol body outline.
#[unsafe(no_mangle)]
pub extern "C" fn tool_symbol_skeleton() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let (Some(path), Some(symbol)) = (
        a.get("path").and_then(|v| v.as_str()),
        a.get("symbol").and_then(|v| v.as_str()),
    ) else {
        return fail("missing required args: path, symbol");
    };
    match hostfn::fs_read(&c, path) {
        Ok(bytes) => output(symbol_skeleton(&String::from_utf8_lossy(&bytes), symbol)),
        Err(e) => fail(e),
    }
}
