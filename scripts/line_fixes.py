import os

INFILE = 'crates/brainiak-mcp/src/lib.rs'

def read_file_lines(path):
    with open(path, 'r', encoding='utf-8') as f:
        return f.readlines()

def write_file_lines(path, lines):
    with open(path, 'w', encoding='utf-8') as f:
        f.writelines(lines)

lines = read_file_lines(INFILE)

# We will define replacements as (start_index, end_index, new_lines)
# start_index and end_index are 0-based (inclusive start, exclusive end)
# We process from bottom to top so line numbers stay valid.

# Replacement definitions. Each block is identified by the line numbers
# from find_missing.py output on the CLEAN file.
replacements = [
    # 1. find_symbol (lines 425-429, 0-based 424-429)
    {
        "label": "find_symbol",
        "start": 424,
        "end": 429,
        "verify": [
            '            let symbol = request\n',
            '                .args\n',
            '                .get("symbol")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing symbol"))?;\n',
        ],
        "new": [
            '            let symbol = match request.args.get("symbol").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("symbol", "Provide the \'symbol\' parameter."),\n',
            '            };\n',
        ],
    },
    # 2. find_file_by_intent (lines 454-458)
    {
        "label": "find_file_by_intent",
        "start": 453,
        "end": 458,
        "verify": [
            '            let intent = request\n',
            '                .args\n',
            '                .get("intent")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing intent"))?;\n',
        ],
        "new": [
            '            let intent = match request.args.get("intent").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("intent", "Provide the \'intent\' parameter."),\n',
            '            };\n',
        ],
    },
    # 3. get_related_tests (lines 549-553)
    {
        "label": "get_related_tests",
        "start": 548,
        "end": 553,
        "verify": [
            '            let target = request\n',
            '                .args\n',
            '                .get("target")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing target"))?;\n',
        ],
        "new": [
            '            let target = match request.args.get("target").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("target", "Provide the \'target\' parameter."),\n',
            '            };\n',
        ],
    },
    # 4. read_file file_path (lines 761-765)
    {
        "label": "read_file file_path",
        "start": 760,
        "end": 765,
        "verify": [
            '            let file_path = request\n',
            '                .args\n',
            '                .get("file_path")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing file_path"))?;\n',
        ],
        "new": [
            '            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("file_path", "Provide the \'file_path\' parameter."),\n',
            '            };\n',
        ],
    },
    # 5. write_file file_path (lines 818-822)
    {
        "label": "write_file file_path",
        "start": 817,
        "end": 822,
        "verify": [
            '            let file_path = request\n',
            '                .args\n',
            '                .get("file_path")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing file_path"))?;\n',
        ],
        "new": [
            '            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("file_path", "Provide the \'file_path\' parameter."),\n',
            '            };\n',
        ],
    },
    # 6. write_file content (lines 823-827)
    {
        "label": "write_file content",
        "start": 822,
        "end": 827,
        "verify": [
            '            let content = request\n',
            '                .args\n',
            '                .get("content")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing content"))?;\n',
        ],
        "new": [
            '            let content = match request.args.get("content").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("content", "Provide the \'content\' parameter."),\n',
            '            };\n',
        ],
    },
    # 7. apply_patch patch (lines 883-887)
    {
        "label": "apply_patch patch",
        "start": 882,
        "end": 887,
        "verify": [
            '            let patch = request\n',
            '                .args\n',
            '                .get("patch")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing patch"))?;\n',
        ],
        "new": [
            '            let patch = match request.args.get("patch").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("patch", "Provide the \'patch\' parameter."),\n',
            '            };\n',
        ],
    },
    # 8. apply_patch file_path (lines 888-892)
    {
        "label": "apply_patch file_path",
        "start": 887,
        "end": 892,
        "verify": [
            '            let file_path = request\n',
            '                .args\n',
            '                .get("file_path")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing file_path"))?;\n',
        ],
        "new": [
            '            let file_path = match request.args.get("file_path").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("file_path", "Provide the \'file_path\' parameter."),\n',
            '            };\n',
        ],
    },
    # 9. run_health_checks task_id (lines 1004-1008)
    {
        "label": "run_health_checks task_id",
        "start": 1003,
        "end": 1008,
        "verify": [
            '            let task_id = request\n',
            '                .args\n',
            '                .get("task_id")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing task_id"))?;\n',
        ],
        "new": [
            '            let task_id = match request.args.get("task_id").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("task_id", "Provide the \'task_id\' parameter."),\n',
            '            };\n',
        ],
    },
    # 10. run_task task_id (lines 1083-1087)
    {
        "label": "run_task task_id",
        "start": 1082,
        "end": 1087,
        "verify": [
            '            let task_id = request\n',
            '                .args\n',
            '                .get("task_id")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing task_id"))?;\n',
        ],
        "new": [
            '            let task_id = match request.args.get("task_id").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("task_id", "Provide the \'task_id\' parameter."),\n',
            '            };\n',
        ],
    },
    # 11. record_memory_event content (lines 1216-1220)
    {
        "label": "record_memory_event content",
        "start": 1215,
        "end": 1220,
        "verify": [
            '            let content = request\n',
            '                .args\n',
            '                .get("content")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing content"))?;\n',
        ],
        "new": [
            '            let content = match request.args.get("content").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("content", "Provide the \'content\' parameter."),\n',
            '            };\n',
        ],
    },
    # 12. search_conversations query (lines 1458-1462)
    {
        "label": "search_conversations query",
        "start": 1457,
        "end": 1462,
        "verify": [
            '            let query = request\n',
            '                .args\n',
            '                .get("query")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing query"))?;\n',
        ],
        "new": [
            '            let query = match request.args.get("query").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("query", "Provide the \'query\' parameter."),\n',
            '            };\n',
        ],
    },
    # 13. configure_subagent profile_id (lines 1566-1570)
    {
        "label": "configure_subagent profile_id",
        "start": 1565,
        "end": 1570,
        "verify": [
            '            let profile_id = request\n',
            '                .args\n',
            '                .get("profile_id")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing profile_id"))?;\n',
        ],
        "new": [
            '            let profile_id = match request.args.get("profile_id").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("profile_id", "Provide the \'profile_id\' parameter."),\n',
            '            };\n',
        ],
    },
    # 14. upsert_memory_event content (lines 1840-1842)
    {
        "label": "upsert_memory_event content",
        "start": 1839,
        "end": 1842,
        "verify": [
            '            let content = request.args.get("content")\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing content"))?;\n',
        ],
        "new": [
            '            let content = match request.args.get("content").and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("content", "Provide the \'content\' parameter."),\n',
            '            };\n',
        ],
    },
    # 15. prepare_context_pack task (lines 1897-1901)
    {
        "label": "prepare_context_pack task",
        "start": 1896,
        "end": 1901,
        "verify": [
            '    let task = request\n',
            '        .args\n',
            '        .get("task")\n',
            '        .and_then(|v| v.as_str())\n',
            '        .ok_or_else(|| anyhow!("missing task"))?;\n',
        ],
        "new": [
            '    let task = match request.args.get("task").and_then(|v| v.as_str()) {\n',
            '        Some(s) => s,\n',
            '        None => return missing_param_response("task", "Provide the \'task\' parameter."),\n',
            '    };\n',
        ],
    },
    # 16. tools/call name (lines 2518-2522)
    {
        "label": "tools/call name",
        "start": 2517,
        "end": 2522,
        "verify": [
            '            let name = params\n',
            '                .and_then(|p| p.get("name"))\n',
            '                .and_then(|v| v.as_str())\n',
            '                .ok_or_else(|| anyhow!("missing tool name in tools/call"))?;\n',
        ],
        "new": [
            '            let name = match params.and_then(|p| p.get("name")).and_then(|v| v.as_str()) {\n',
            '                Some(s) => s,\n',
            '                None => return missing_param_response("name", "Provide the \'name\' parameter for tools/call."),\n',
            '            };\n',
        ],
    },
]

# Sort by start descending (bottom to top)
replacements.sort(key=lambda r: r["start"], reverse=True)

all_ok = True
for r in replacements:
    start, end = r["start"], r["end"]
    actual = lines[start:end]
    if actual == r["verify"]:
        lines[start:end] = r["new"]
        print(f"OK: {r['label']} replaced (lines {start+1}-{end})")
    else:
        print(f"MISMATCH: {r['label']} (lines {start+1}-{end})")
        print(f"  Expected:")
        for l in r["verify"]:
            print(f"    {repr(l)}")
        print(f"  Actual:")
        for l in actual:
            print(f"    {repr(l)}")
        all_ok = False

# Also add missing_param_response before handle_tool helper
def add_helper(lines):
    for i, line in enumerate(lines):
        if 'pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {' in line:
            helper_lines = [
                '/// Produces a structured error when a required parameter is missing.\n',
                'fn missing_param_response(param: &str, hint: &str) -> Result<ToolResponse> {\n',
                '    Ok(ToolResponse {\n',
                '        ok: false,\n',
                '        output: serde_json::json!({\n',
                '            "error": "missing_param",\n',
                '            "message": format!("missing required parameter: {}", param),\n',
                '            "hint": hint,\n',
                '        }),\n',
                '    })\n',
                '}\n',
                '\n',
            ]
            lines[i:i] = helper_lines
            print(f"OK: Added missing_param_response before handle_tool at line {i+1}")
            return True
    return False

if not add_helper(lines):
    print("ERROR: Could not find handle_tool signature")
    all_ok = False

if all_ok:
    write_file_lines(INFILE, lines)
    print("Done, file written.")
else:
    print("Some replacements failed. File NOT written.")
