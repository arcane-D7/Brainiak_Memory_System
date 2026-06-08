import sys

FILE = r"crates\brainiak-mcp\src\lib.rs"

with open(FILE, "r", encoding="utf-8") as f:
    text = f.read()

# Check prepare_context_pack call
if '"prepare_context_pack" => prepare_context_pack(request, index, resolved_project_id.as_deref(), &db_path),' in text:
    print("prepare_context_pack call found.")
else:
    print("prepare_context_pack call NOT found.")

# Check prepare_context_pack signature
if 'fn prepare_context_pack(' in text:
    print("prepare_context_pack signature found.")
else:
    print("prepare_context_pack signature NOT found.")

# Check block_in_place in search_workspace_memory
if 'tokio::task::block_in_place' in text:
    print("block_in_place found.")
else:
    print("block_in_place NOT found.")

# Check handle_tool signature
if 'pub fn handle_tool(' in text:
    print("handle_tool is sync.")
elif 'pub async fn handle_tool(' in text:
    print("handle_tool is already async.")

# Check handle_jsonrpc_message
if 'fn handle_jsonrpc_message' in text:
    print("handle_jsonrpc_message is sync.")
elif 'async fn handle_jsonrpc_message' in text:
    print("handle_jsonrpc_message is already async.")
