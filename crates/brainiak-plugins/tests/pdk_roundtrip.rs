//! Round-trip conformance test (S83-001 acceptance): a brainiak-pdk-built
//! wasm module loads through the S81 WasmRuntime and executes a tool call.
//!
//! The echo wasm artifact is produced by `cargo build -p brainiak-pdk-echo
//! --target wasm32-wasip1`. When the artifact is absent (fresh clone
//! without the wasm target), the test self-skips.

use brainiak_plugins::{DiscoveredPlugin, PluginManifest, WasmRuntime};

fn echo_wasm_path() -> Option<std::path::PathBuf> {
    // Anchor on the workspace root (CARGO_MANIFEST_DIR = crates/brainiak-plugins).
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .ok()?;
    let candidates = [
        root.join(
            "crates/brainiak-pdk/examples/echo/target/wasm32-wasip1/debug/brainiak_pdk_echo.wasm",
        ),
        root.join("target/wasm32-wasip1/debug/brainiak_pdk_echo.wasm"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

#[test]
fn pdk_echo_round_trip_through_wasm_runtime() {
    let Some(wasm) = echo_wasm_path() else {
        eprintln!(
            "skipping: echo wasm artifact not built (rustup target add wasm32-wasip1; cargo build -p brainiak-pdk-echo --target wasm32-wasip1)"
        );
        return;
    };

    let manifest = PluginManifest {
        name: "echo".into(),
        version: "0.3.1".into(),
        abi_version: brainiak_plugins::HOST_ABI_VERSION,
        kind: brainiak_plugins::PluginKind::Tool,
        description: "pdk echo fixture".into(),
        tools: vec![brainiak_plugins::PluginToolDef {
            name: "echo".into(),
            description: "echo args".into(),
            parameters: serde_json::json!({"type": "object"}),
        }],
        views: vec![],
        permissions: vec![],
        sha256: String::new(), // fixture: skip integrity gate
    };
    let plugin = DiscoveredPlugin {
        manifest,
        wasm_path: wasm,
    };

    let rt = WasmRuntime::new();
    let request = serde_json::json!({
        "workspace_id": "ws",
        "request_id": "t1",
        "granted": [],
        "args": { "hello": "brainiak" }
    });
    let out = rt
        .call_tool(&plugin, "echo", &request.to_string())
        .expect("echo tool call must succeed");
    let parsed: serde_json::Value = serde_json::from_str(&out).expect("valid json out");
    assert_eq!(parsed["ok"], true);
    assert_eq!(
        parsed["output"]["echoed"]["hello"],
        serde_json::json!("brainiak")
    );
}
