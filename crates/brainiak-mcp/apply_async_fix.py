import sys

FILE = r"crates\brainiak-mcp\src\lib.rs"

with open(FILE, "r", encoding="utf-8") as f:
    text = f.read()

replacements = []

# 1. handle_tool signature
replacements.append((
    "pub fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {",
    "pub async fn handle_tool(request: &ToolRequest, index: &IndexOutput) -> Result<ToolResponse> {"
))

# 2. handle_jsonrpc_message signature
replacements.append((
    "fn handle_jsonrpc_message(\n    msg: &serde_json::Value,\n    base_dir: &str,\n) -> Result<Option<serde_json::Value>> {",
    "async fn handle_jsonrpc_message(\n    msg: &serde_json::Value,\n    base_dir: &str,\n) -> Result<Option<serde_json::Value>> {"
))

# 3. handle_tool call inside handle_jsonrpc_message
replacements.append((
    "let resp = handle_tool(&req, &index)?;",
    "let resp = handle_tool(&req, &index).await?;"
))

# 4. prepare_context_pack call in match
replacements.append((
    '"prepare_context_pack" => prepare_context_pack(request, index, resolved_project_id.as_deref(), &db_path),',
    '"prepare_context_pack" => prepare_context_pack(request, index, resolved_project_id.as_deref(), &db_path).await,'
))

# 5. prepare_context_pack signature
replacements.append((
    "fn prepare_context_pack(\n    request: &ToolRequest,\n    index: &IndexOutput,\n    resolved_project_id: Option<&str>,\n    db_path: &str,\n) -> Result<ToolResponse> {",
    "async fn prepare_context_pack(\n    request: &ToolRequest,\n    index: &IndexOutput,\n    resolved_project_id: Option<&str>,\n    db_path: &str,\n) -> Result<ToolResponse> {"
))

# 6. prepare_context_pack block_in_place replacement
old_pcp_block = '''    let query_emb: Option<Vec<f32>> =
        tokio::runtime::Handle::try_current()
            .ok()
            .and_then(|handle| {
                handle.block_on(try_embed_query(&db_path, task))
            });'''
new_pcp_block = '''    let query_emb: Option<Vec<f32>> =
        try_embed_query(&db_path, task).await;'''
replacements.append((old_pcp_block, new_pcp_block))

# 7. search_workspace_memory block_in_place replacement
old_swm_block = '''            // Fall back to block_in_place when inside a Tokio runtime so the
                // async embedding task can run on the same runtime without deadlocking.
                let query_emb: Option<Vec<f32>> = if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    tokio::task::block_in_place(|| {
                        handle.block_on(try_embed_query(dp, query))
                    })
                } else {
                    None
                };'''
new_swm_block = '''                let query_emb: Option<Vec<f32>> =
                    try_embed_query(dp, query).await;'''
replacements.append((old_swm_block, new_swm_block))

# 8. serve_stdio loop: create runtime and block_on
old_stdio_loop = '''        match handle_jsonrpc_message(&msg, base_dir) {'''
new_stdio_loop = '''        let rt = tokio::runtime::Runtime::new()?;
        match rt.block_on(handle_jsonrpc_message(&msg, base_dir)) {'''
replacements.append((old_stdio_loop, new_stdio_loop))

# 9. serve_http: add .await
old_http_call = '''        match handle_jsonrpc_message(&msg, &state.base_dir) {'''
new_http_call = '''        match handle_jsonrpc_message(&msg, &state.base_dir).await {'''
replacements.append((old_http_call, new_http_call))

# 10. Test callers: handle_tool
# We will replace simple calls using a runtime block_on to avoid needing #[tokio::test] macro.
# But the match strings need to be exact.
# Since every test function calls handle_tool with different patterns, let's use a script approach after.

# 11. Missing parameter for search_workspace_memory prepare_context_pack match call is already done.

# Apply simple replacements first
for old, new in replacements:
    if old in text:
        text = text.replace(old, new, 1)
    else:
        print(f"WARNING: could not find:\n{old[:80]}...")

# 12. Fix tests that call handle_tool directly.
# Replace patterns like:
#   let result = handle_tool(&r, &empty_index());
# with
#   let result = tokio::runtime::Runtime::new().unwrap().block_on(handle_tool(&r, &empty_index()));
# But since tests call handle_tool in multiple ways, let's do regex.
import re

def wrap_test_call(match_obj):
    """Wraps handle_tool(...) calls inside test functions with block_on."""
    before = match_obj.group(1)
    call = match_obj.group(2)
    after = match_obj.group(3)
    return f'{before}tokio::runtime::Runtime::new().unwrap().block_on({call}){after}'

# Pattern: handle_tool(&r, ...) appears inside test fn bodies.
# We match handle_tool(&r, &empty_index() etc. with optional .unwrap() or .unwrap_err() after
# and wrap only the handle_tool(...).
text = re.sub(
    r'(\n\s+let\s+(?:result|resp|err)\s*=\s*)handle_tool((?:&\w+[,\s]+&\w+\([^)]*\)(?:\.unwrap\(\)|\.unwrap_err\(\))?))',
    lambda m: f'{m.group(1)}tokio::runtime::Runtime::new().unwrap().block_on(handle_tool{m.group(2)}',
    text
)

# But that's not matching all variants. Let's just use a simpler replacement:
# Replace every occurrence of "handle_tool(&" not preceded by ".block_on(" inside test functions.
# Since we have limited patterns, let's enumerate them:
test_patterns = [
    ('let result = handle_tool(&r, &empty_index());', 'let result = tokio::runtime::Runtime::new().unwrap().block_on(handle_tool(&r, &empty_index()));'),
    ('let resp = handle_tool(&r, &empty_index()).unwrap();', 'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_tool(&r, &empty_index())).unwrap();'),
    ('let err = handle_tool(&r, &empty_index()).unwrap_err();', 'let err = tokio::runtime::Runtime::new().unwrap().block_on(handle_tool(&r, &empty_index())).unwrap_err();'),
    ('let resp = handle_tool(&r, &index).unwrap();', 'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_tool(&r, &index)).unwrap();'),
]

for old, new in test_patterns:
    if old in text:
        text = text.replace(old, new)
    else:
        print(f"WARNING: test pattern not found: {old}")

with open(FILE, "w", encoding="utf-8") as f:
    f.write(text)

print("Async fix applied. Check for warnings above.")
