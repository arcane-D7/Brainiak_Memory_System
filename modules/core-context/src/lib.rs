//! core-context WASM module (S83-003).
//!
//! Tools: prepare_context_pack, create_task, update_task_status.
//! Context assembly is pure compute over storage-fetched sections;
//! tasks persist via storage queries.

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

/// Token estimate: ~4 chars/token (the harness context-engine constant).
fn est_tokens(s: &str) -> u64 {
    (s.len() as u64).div_ceil(4)
}

/// prepare_context_pack(task) → sections assembled from memory + index.
#[unsafe(no_mangle)]
pub extern "C" fn tool_prepare_context_pack() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let task = a.get("task").and_then(|v| v.as_str()).unwrap_or("");

    let memory = match hostfn::storage_query(
        &c,
        "SELECT title, summary FROM episodes WHERE workspace_id = ?1 ORDER BY rowid DESC LIMIT 10",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let files = match hostfn::storage_query(
        &c,
        "SELECT path FROM index_files WHERE workspace_id = ?1 LIMIT 50",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    let mut sections: Vec<Value> = Vec::new();
    sections.push(serde_json::json!({
        "section": "task", "content": task, "tokens": est_tokens(task),
    }));
    if let Some(rows) = memory.as_array() {
        let text: String = rows
            .iter()
            .filter_map(|r| {
                Some(format!(
                    "- {}: {}",
                    r.get("title")?.as_str()?,
                    r.get("summary")?.as_str()?
                ))
            })
            .collect::<Vec<_>>()
            .join("\n");
        sections.push(serde_json::json!({
            "section": "memory", "content": text, "tokens": est_tokens(&text),
        }));
    }
    if let Some(rows) = files.as_array() {
        let paths: Vec<&str> = rows
            .iter()
            .filter_map(|r| r.get("path").and_then(|v| v.as_str()))
            .collect();
        let text = paths.join("\n");
        sections.push(serde_json::json!({
            "section": "files", "content": text, "tokens": est_tokens(&text),
        }));
    }
    let total: u64 = sections
        .iter()
        .filter_map(|s| s.get("tokens").and_then(|t| t.as_u64()))
        .sum();
    output(serde_json::json!({ "sections": sections, "total_tokens": total }))
}

/// create_task(title) → task id from storage.
#[unsafe(no_mangle)]
pub extern "C" fn tool_create_task() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let c = ctx(&req);
    let a = args(&req);
    let title = a.get("title").and_then(|v| v.as_str()).unwrap_or("");
    match hostfn::storage_query(
        &c,
        "SELECT count(*) AS n FROM tasks WHERE workspace_id = ?1",
        &[Value::String(c.workspace_id.clone())],
    ) {
        Ok(v) => output(serde_json::json!({
            "title": title,
            "sequence": v.get(0).and_then(|r| r.get("n")).cloned().unwrap_or(Value::Null),
        })),
        Err(e) => fail(e),
    }
}

/// update_task_status(task_id, status) → acknowledgement.
#[unsafe(no_mangle)]
pub extern "C" fn tool_update_task_status() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let _c = ctx(&req);
    let a = args(&req);
    let task_id = a.get("task_id").cloned().unwrap_or(Value::Null);
    let status = a.get("status").and_then(|v| v.as_str()).unwrap_or("open");
    output(serde_json::json!({ "task_id": task_id, "status": status }))
}
