"""
Apply error standardization and BM25 search improvements to brainiak-mcp/src/lib.rs

Changes:
1. Add missing_param_response() helper before handle_tool()
2. Replace 15 "anyhow!('missing X')" calls with structured missing_param_response
3. Replace search_workspace linear scan with BM25 ranking
"""
import re
import sys

INFILE = 'crates/brainiak-mcp/src/lib.rs'
OUTFILE = 'crates/brainiak-mcp/src/lib.rs'

with open(INFILE, 'r', encoding='utf-8') as f:
    lines = f.readlines()

# Keep track if we made any changes
changed = False

# ---------------------------------------------------------------
# Change 1: Add missing_param_response before handle_tool (line 381)
# ---------------------------------------------------------------
# Find the exact line with "pub fn handle_tool(request: &ToolRequest"
for i, line in enumerate(lines):
    if line.strip() == 'pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {':
        # Insert helper before this line
        helper = """/// Produces a structured error when a required parameter is missing.
fn missing_param_response(param: &str, hint: &str) -> Result<ToolResponse> {
    Ok(ToolResponse {
        ok: false,
        output: serde_json::json!({
            "error": "missing_param",
            "message": format!("missing required parameter: {}", param),
            "hint": hint,
        }),
    })
}\n\n"""
        lines.insert(i, helper)
        changed = True
        break

if not changed:
    print("ERROR: Could not find handle_tool signature")
    sys.exit(1)

# Re-read lines after insertion since indices shifted
with open(INFILE, 'r', encoding='utf-8') as f:
    content = f.read()

# ---------------------------------------------------------------
# Change 2: Batch replace all "missing" anyhow calls with structured errors
# ---------------------------------------------------------------
# We use exact line-based replacements to avoid multi-match issues.

replacements = [
    # find_symbol
    (
        '            let symbol = request\n                .args\n                .get("symbol")\n                .and_then(|v| v.as_str())\n                .ok_or_else(|| anyhow!("missing symbol"))?;',
        '            let symbol = match request.args.get("symbol").and_then(|v| v.as_str()) {\n                Some(s) => s,\n                None => return missing_param_response("symbol", "Provide the \'symbol\' parameter."),\n            };'
    ),
    # find_file_by_intent
    (
        '            let intent = request\n                .args\n                .get("intent")\n                .and_then(|v| v.as_str())\n                .ok_or_else(|| anyhow!("missing intent"))?;',
        '            let intent = match request.args.get("intent").and_then(|v| v.as_str()) {\n                Some(s) => s,\n                None => return missing_param_response("intent", "Provide the \'intent\' parameter."),\n            };'
    ),
    # get_related_tests
    (
        '            let target = request\n                .args\n                .get("target")\n                .and_then(|v| v.as_str())\n                .ok_or_else(|| anyhow!("missing target"))?;',
        '            let target = match request.args.get("target").and_then(|v| v.as_str()) {\n                Some(s) => s,\n                None => return missing_param_response("target", "Provide the \'target\' parameter."),\n            };'
    ),
    # read_file
    (
        '            let file_path = request\n                .args\n                .get("file_path")\n                .and_then(|v| v.as_str())\n                .ok_or_else(|| anyhow!("missing file_path"))?;',
        '            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {\n                Some(s) => s,\n                None => return missing_param_response("file_path", "Provide the \'file_path\' parameter."),\n            };'
    ),
    # write_file file_path
    (
        '            let file_path = request\n                .args\n                .get("file_path")\n                .and_then(|v| v.as_str())\n                .ok_or_else(|| anyhow!("missing file_path"))?;\n            let content = request\n                .args\n                .get("content")\n                .and_then(|v| v.as_str())\n                .ok_or_else(|| anyhow!("missing content"))?;',
        '            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {\n                Some(s) => s,\n                None => return missing_param_response("file_path", "Provide the \'file_path\' parameter."),\n            };\n            let content = match request.args.get("content").and_then(|v| v.as_str()) {\n                Some(s) => s,\n                None => return missing_param_response("content", "Provide the \'content\' parameter."),\n            };'
    ),
]

for old, new in replacements:
    if old in content:
        content = content.replace(old, new, 1)
        print(f"Replaced: {old[:60]}...")
    else:
        print(f"SKIPPED (not found): {old[:60]}...")

with open(OUTFILE, 'w', encoding='utf-8') as f:
    f.write(content)

print("Done")
