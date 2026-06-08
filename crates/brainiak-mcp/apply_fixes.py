import re
import sys

FILE = r"crates\brainiak-mcp\src\lib.rs"

with open(FILE, "r", encoding="utf-8") as f:
    text = f.read()

# ---- Helper 1: get_str_param ----
HELPER = """pub fn get_str_param<'a>(request: &'a ToolRequest, param: &str) -> Result<&'a str> {
    match request.args.get(param).and_then(|v| v.as_str()) {
        Some(s) => Ok(s),
        None => Err(anyhow!(
            "{{\"error\":\"missing_param\",\"message\":\"missing required parameter: {}\",\"hint\":\"Provide the '{}' parameter in the tool request.\"}}",
            param, param
        )),
    }
}

pub fn get_u64_param(request: &ToolRequest, param: &str, default: u64) -> u64 {
    request.args.get(param).and_then(|v| v.as_u64()).unwrap_or(default)
}

"""

# Insert before pub fn handle_tool
text = text.replace(
    "pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {",
    HELPER + "pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {",
)

# ---- Replace each ok_or_else pattern using exact multi-line strings ----
# 1. find_symbol: missing symbol
old = '''            let symbol = request
                .args
                .get("symbol")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing symbol"))?;'''
new = '''            let symbol = get_str_param(request, "symbol")?;'''
text = text.replace(old, new)

# 2. find_file_by_intent: missing intent
old = '''            let intent = request
                .args
                .get("intent")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing intent"))?;'''
new = '''            let intent = get_str_param(request, "intent")?;'''
text = text.replace(old, new)

# 3. get_related_tests: missing target
old = '''            let target = request
                .args
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing target"))?;'''
new = '''            let target = get_str_param(request, "target")?;'''
text = text.replace(old, new)

# 4. read_file: missing file_path
old = '''            let file_path = request
                .args
                .get("file_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing file_path"))?;'''
new = '''            let file_path = get_str_param(request, "file_path")?;'''
text = text.replace(old, new)

# 5. write_file: missing file_path
old = '''            let file_path = request
                .args
                .get("file_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing file_path"))?;'''
new = '''            let file_path = get_str_param(request, "file_path")?;'''
if old in text:
    text = text.replace(old, new, 1)  # only first occurrence (read_file already replaced)

# 6. write_file: missing content
old = '''            let content = request
                .args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;'''
new = '''            let content = get_str_param(request, "content")?;'''
text = text.replace(old, new)

# 7. apply_patch: missing patch
old = '''            let patch = request
                .args
                .get("patch")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing patch"))?;'''
new = '''            let patch = get_str_param(request, "patch")?;'''
text = text.replace(old, new)

# 8. apply_patch: missing file_path
old = '''            let file_path = request
                .args
                .get("file_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing file_path"))?;'''
new = '''            let file_path = get_str_param(request, "file_path")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 9. run_health_checks: missing task_id
old = '''            let task_id = request
                .args
                .get("task_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing task_id"))?;'''
new = '''            let task_id = get_str_param(request, "task_id")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 10. run_task: missing task_id
old = '''            let task_id = request
                .args
                .get("task_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing task_id"))?;'''
new = '''            let task_id = get_str_param(request, "task_id")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 11. configure_subagent: missing content
old = '''            let content = request
                .args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;'''
new = '''            let content = get_str_param(request, "content")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 12. search_conversations: missing query
old = '''            let query = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing query"))?;'''
new = '''            let query = get_str_param(request, "query")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 13. upsert_memory_event: missing profile_id
old = '''            let profile_id = request
                .args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing profile_id"))?;'''
new = '''            let profile_id = get_str_param(request, "profile_id")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 14. upsert_memory_event: missing content
old = '''            let content = request
                .args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;'''
new = '''            let content = get_str_param(request, "content")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 15. prepare_context_pack: missing task
old = '''            let task = request
                .args
                .get("task")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing task"))?;'''
new = '''            let task = get_str_param(request, "task")?;'''
if old in text:
    text = text.replace(old, new, 1)

# 16. handle_jsonrpc_message: missing tool name in tools/call
old = '''            let tool_name = request["params"]["name"]
                .as_str()
                .ok_or_else(|| anyhow!("missing tool name in tools/call"))?;'''
new = '''            let tool_name = request["params"]["name"]
                .as_str()
                .ok_or_else(|| anyhow!("missing tool name in tools/call"))?;'''
# NOTE: leave this one as-is for now — it can stay anyhow because it's an internal tools/call protocol error, not a real tool parameter

# ---- Update test ----
old_test = '''    #[test]
    fn find_symbol_missing_arg_returns_error() {
        let r = req("find_symbol", serde_json::json!({}));
        assert!(handle_tool(&r, &empty_index()).is_err());
    }'''
new_test = '''    #[test]
    fn find_symbol_missing_arg_returns_error() {
        let r = req("find_symbol", serde_json::json!({}));
        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(!resp.ok);
        assert_eq!(resp.output["error"], "missing_param");
    }'''
text = text.replace(old_test, new_test)

# Write back
with open(FILE, "w", encoding="utf-8") as f:
    f.write(text)

print("Done. Replaced ok_or_else patterns and updated test.")
