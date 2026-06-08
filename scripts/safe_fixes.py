"""
Apply targeted changes to brainiak-mcp/src/lib.rs using unique markers.

This script finds specific code blocks by their surrounding unique markers
and replaces them with corrected versions.
"""

def replace_block(content, start_marker, old_block, new_block):
    """Replace the first occurrence of old_block that appears after start_marker."""
    idx = content.find(start_marker)
    if idx == -1:
        print(f"WARN: start_marker not found: {start_marker[:50]}")
        return content, False
    
    after = content[idx + len(start_marker):]
    block_idx = after.find(old_block)
    if block_idx == -1:
        print(f"WARN: old_block not found after marker: {old_block[:50]}")
        return content, False
    
    # Replace
    new_after = after.replace(old_block, new_block, 1)
    if new_after == after:
        print(f"WARN: replace had no effect")
        return content, False
    
    result = content[:idx + len(start_marker)] + new_after
    print(f"OK: Replaced {old_block[:60]}...")
    return result, True


with open('crates/brainiak-mcp/src/lib.rs', 'r', encoding='utf-8') as f:
    content = f.read()

# -----------------------------------------------------------------------------
# Change 1: Add missing_param_response before handle_tool
# -----------------------------------------------------------------------------
handle_tool_sig = 'pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {'
helper = '''/// Produces a structured error when a required parameter is missing.
fn missing_param_response(param: &str, hint: &str) -> Result<ToolResponse> {
    Ok(ToolResponse {
        ok: false,
        output: serde_json::json!({
            "error": "missing_param",
            "message": format!("missing required parameter: {}", param),
            "hint": hint,
        }),
    })
}

pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {'''

if handle_tool_sig in content:
    content = content.replace(handle_tool_sig, helper, 1)
    print("OK: Added missing_param_response")
else:
    print("ERROR: handle_tool_sig not found")

# -----------------------------------------------------------------------------
# Change 2: Replace missing-symbol error
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"find_symbol" => {',
    '''            let symbol = request
                .args
                .get("symbol")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing symbol"))?;''',
    '''            let symbol = match request.args.get("symbol").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("symbol", "Provide the 'symbol' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 3: Replace missing-intent error
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"find_file_by_intent" => {',
    '''            let intent = request
                .args
                .get("intent")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing intent"))?;''',
    '''            let intent = match request.args.get("intent").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("intent", "Provide the 'intent' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 4: Replace missing-target error
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"get_related_tests" => {',
    '''            let target = request
                .args
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing target"))?;''',
    '''            let target = match request.args.get("target").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("target", "Provide the 'target' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 5: Replace read_file missing file_path
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"read_file" => {',
    '''            let file_path = request
                .args
                .get("file_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing file_path"))?;''',
    '''            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("file_path", "Provide the 'file_path' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 6: Replace write_file missing file_path + content
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"write_file" => {',
    '''            let file_path = request
                .args
                .get("file_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing file_path"))?;
            let content = request
                .args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;''',
    '''            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("file_path", "Provide the 'file_path' parameter."),
            };
            let content = match request.args.get("content").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("content", "Provide the 'content' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 7: Replace apply_patch missing patch + file_path
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"apply_patch" => {',
    '''            let patch = request
                .args
                .get("patch")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing patch"))?;
            let file_path = request
                .args
                .get("file_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing file_path"))?;''',
    '''            let patch = match request.args.get("patch").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("patch", "Provide the 'patch' parameter."),
            };
            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("file_path", "Provide the 'file_path' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 8: Replace run_health_checks missing task_id
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"run_health_checks" => {',
    '''            let task_id = request
                .args
                .get("task_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing task_id"))?;''',
    '''            let task_id = match request.args.get("task_id").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("task_id", "Provide the 'task_id' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 9: Replace run_task missing task_id
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"run_task" => {',
    '''            let task_id = request
                .args
                .get("task_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing task_id"))?;''',
    '''            let task_id = match request.args.get("task_id").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("task_id", "Provide the 'task_id' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 10: Replace record_memory_event missing content
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"record_memory_event" => {',
    '''            let content = request
                .args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;''',
    '''            let content = match request.args.get("content").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("content", "Provide the 'content' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 11: Replace search_conversations missing query
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"search_conversations" => {',
    '''            let query = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing query"))?;''',
    '''            let query = match request.args.get("query").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("query", "Provide the 'query' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 12: Replace configure_subagent missing profile_id
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"configure_subagent" => {',
    '''            let profile_id = request
                .args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing profile_id"))?;''',
    '''            let profile_id = match request.args.get("profile_id").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("profile_id", "Provide the 'profile_id' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 13: Replace upsert_memory_event missing content
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    '"upsert_memory_event" => {',
    '''            let content = request.args.get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing content"))?;''',
    '''            let content = match request.args.get("content").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return missing_param_response("content", "Provide the 'content' parameter."),
            };'''
)

# -----------------------------------------------------------------------------
# Change 14: Replace prepare_context_pack missing task
# -----------------------------------------------------------------------------
content, ok = replace_block(
    content,
    'fn prepare_context_pack(',
    '''    let task = request
        .args
        .get("task")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing task"))?;''',
    '''    let task = match request.args.get("task").and_then(|v| v.as_str()) {
        Some(s) => s,
        None => return missing_param_response("task", "Provide the 'task' parameter."),
    };'''
)

# Write result
with open('crates/brainiak-mcp/src/lib.rs', 'w', encoding='utf-8') as f:
    f.write(content)

print("Done")
