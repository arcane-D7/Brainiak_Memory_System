import sys

FILE = r"crates\brainiak-mcp\src\lib.rs"

with open(FILE, "r", encoding="utf-8") as f:
    text = f.read()

# Replace test calls to handle_jsonrpc_message that need .await
replacements = [
    # 1. handle_jsonrpc_message in test functions 1
    (
        'let resp = handle_jsonrpc_message(&msg, ".").unwrap().unwrap();\n        assert_eq!(resp["jsonrpc"].as_str().unwrap(), "2.0");',
        'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_jsonrpc_message(&msg, ".")).unwrap().unwrap();\n        assert_eq!(resp["jsonrpc"].as_str().unwrap(), "2.0");'
    ),
    # 2. jsonrpc_ping
    (
        'let resp = handle_jsonrpc_message(&msg, ".").unwrap().unwrap();\n        assert_eq!(resp["id"].as_i64().unwrap(), 2);',
        'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_jsonrpc_message(&msg, ".")).unwrap().unwrap();\n        assert_eq!(resp["id"].as_i64().unwrap(), 2);'
    ),
    # 3. jsonrpc_tools_list
    (
        'let resp = handle_jsonrpc_message(&msg, ".").unwrap().unwrap();\n        let tools = &resp["result"]["tools"];',
        'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_jsonrpc_message(&msg, ".")).unwrap().unwrap();\n        let tools = &resp["result"]["tools"];'
    ),
    # 4. jsonrpc_notification
    (
        'let resp = handle_jsonrpc_message(&notification, ".").unwrap();\n        assert!(resp.is_none(),',
        'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_jsonrpc_message(&notification, ".")).unwrap();\n        assert!(resp.is_none(),'
    ),
    # 5. jsonrpc_unknown_method
    (
        'let resp = handle_jsonrpc_message(&msg, ".").unwrap().unwrap();\n        let error = &resp["error"];',
        'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_jsonrpc_message(&msg, ".")).unwrap().unwrap();\n        let error = &resp["error"];'
    ),
    # 6. jsonrpc_tools_call_get_orientation_works
    (
        'let resp = handle_jsonrpc_message(&msg, ".").unwrap().unwrap();\n        assert!(\n            resp.get("error").is_none(),',
        'let resp = tokio::runtime::Runtime::new().unwrap().block_on(handle_jsonrpc_message(&msg, ".")).unwrap().unwrap();\n        assert!(\n            resp.get("error").is_none(),'
    ),
]

for old, new in replacements:
    if old in text:
        text = text.replace(old, new, 1)
        print(f"Replaced: {old[:50]}...")
    else:
        print(f"WARNING: not found: {old[:50]}...")

with open(FILE, "w", encoding="utf-8") as f:
    f.write(text)

print("Done fixing test handle_jsonrpc_message calls.")
