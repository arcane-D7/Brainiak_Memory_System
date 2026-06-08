import re

with open('crates/brainiak-mcp/src/lib.rs', 'r', encoding='utf-8') as f:
    src = f.read()

# Fix 1: Replace the entire mcp_tools_manifest() hardcoded function with ToolRegistry-based version
old_start = 'fn mcp_tools_manifest() -> serde_json::Value {\n    serde_json::json!(['
if old_start in src:
    # Find the end of the function
    end_marker = '    ])\n}\n\n// ---------------------------------------------------------------------------\n// HTTP server'
    if end_marker in src:
        start_idx = src.index(old_start)
        end_idx = src.index(end_marker) + len('    ])\n}')
        old_block = src[start_idx:end_idx]

        new_block = '''fn mcp_tools_manifest() -> serde_json::Value {
    let tools: Vec<serde_json::Value> = tool_registry()
        .iter()
        .map(|t| {
            serde_json::json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": t.input_schema.clone(),
            })
        })
        .collect();
    serde_json::json!(tools)
}

/// Returns a slice to the lazily-initialized global tool registry.
pub fn tool_registry() -> &'static [ToolInfo] {
    static TOOL_REGISTRY: std::sync::OnceLock<Vec<ToolInfo>> = std::sync::OnceLock::new();
    TOOL_REGISTRY.get_or_init(build_tool_registry).as_slice()
}'''

        src = src[:start_idx] + new_block + src[end_idx:]
        print('Fix 1: Replaced mcp_tools_manifest with ToolRegistry + OnceLock')
    else:
        print('Fix 1 ERROR: end_marker not found')
else:
    print('Fix 1: SKIPPED - old_start not found, mcp_tools_manifest may already be fixed')

# Fix 2: Update test name and count (always do this)
src = src.replace(
    'fn jsonrpc_tools_list_returns_26_tools()',
    'fn jsonrpc_tools_list_returns_27_tools()'
)
src = src.replace(
    'assert_eq!(tools_arr.len(), 26, "Expected 26 tools in manifest");',
    'assert_eq!(tools_arr.len(), 27, "Expected 27 tools in manifest");'
)

# Fix 3: handle_tool should be sync - if it's async, revert
if 'pub async fn handle_tool' in src:
    # Need to revert async back to sync
    # But we need to also fix prepare_context_pack which calls .await
    print('WARNING: handle_tool is async - needs reverting. Do this manually.')

# Write back
with open('crates/brainiak-mcp/src/lib.rs', 'w', encoding='utf-8') as f:
    f.write(src)

print('Done')
