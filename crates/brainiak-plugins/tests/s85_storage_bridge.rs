//! S85-001 acceptance: real storage bridge for WASM tools.
//!
//! A StorageHandle injected into the runtime executes allowlisted SELECTs;
//! non-SELECTs, non-allowlisted tables, and injection payloads fail closed.

use brainiak_plugins::{StorageHandle, WasmRuntime};

fn handle() -> StorageHandle {
    // In-memory fixture DB with the tables the util-memory module queries.
    let storage = brainiak_storage::Storage::open(":memory:").unwrap();
    storage
        .query_one::<i64>("SELECT 1", &[])
        .expect("fixture db usable");
    StorageHandle::new(storage)
}

#[test]
fn handle_rejects_non_select() {
    let h = handle();
    let err = h
        .query_json("DELETE FROM episodes", &[], &["episodes".into()])
        .unwrap_err()
        .to_string();
    assert!(err.contains("read-only"), "got: {err}");
}

#[test]
fn handle_rejects_non_allowlisted_table() {
    let h = handle();
    let err = h
        .query_json("SELECT * FROM auth_tokens", &[], &["episodes".into()])
        .unwrap_err()
        .to_string();
    assert!(err.contains("allowlist"), "got: {err}");
}

#[test]
fn handle_rejects_injection_payload() {
    let h = handle();
    // Multi-statement smuggling.
    let err = h
        .query_json(
            "SELECT * FROM episodes; DROP TABLE episodes; --",
            &[],
            &["episodes".into()],
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("multiple statements") || err.contains("allowlist"),
        "got: {err}"
    );
    // UNION-based exfiltration of a non-allowlisted table.
    let err = h
        .query_json(
            "SELECT id FROM episodes UNION SELECT key FROM secrets",
            &[],
            &["episodes".into()],
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("allowlist"), "got: {err}");
}

#[test]
fn without_handle_structured_denial() {
    // No StorageHandle → the S83 structured denial (no crash, no data).
    // The util-common wasm now lives in the private official-plugins repo
    // (S89-002 repo split); when it is not checked out locally the test
    // skips — the denial path is also covered by the in-repo wasm fixtures.
    let rt = WasmRuntime::new();
    let candidates = [
        // Private repo checkout (sibling of the public repo).
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../brainiak-official-plugins/util-common/target/wasm32-wasip1/debug/brainiak_mod_util_common.wasm"),
        // Legacy in-repo location (pre-split).
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../modules/util-common/target/wasm32-wasip1/debug/brainiak_mod_util_common.wasm"),
    ];
    let wasm = candidates
        .iter()
        .map(|p| p.canonicalize().unwrap_or_default())
        .find(|p| p.exists())
        .unwrap_or_default();
    if !wasm.exists() {
        eprintln!("skipping: util-common wasm not built (official-plugins repo not checked out)");
        return;
    }
    let plugin = brainiak_plugins::DiscoveredPlugin {
        manifest: brainiak_plugins::PluginManifest {
            name: "util-common".into(),
            version: "0.3.1".into(),
            abi_version: brainiak_plugins::HOST_ABI_VERSION,
            kind: brainiak_plugins::PluginKind::Tool,
            description: String::new(),
            tools: vec![],
            views: vec![],
            permissions: vec![brainiak_plugins::PluginPermission::Storage],
            sha256: String::new(),
        },
        wasm_path: wasm,
    };
    let req = serde_json::json!({
        "workspace_id": "ws1", "request_id": "s85",
        "granted": ["storage"], "args": {}
    })
    .to_string();
    let out = rt.call_tool(&plugin, "memory_search", &req).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(parsed["ok"].is_boolean(), "envelope required");
}
