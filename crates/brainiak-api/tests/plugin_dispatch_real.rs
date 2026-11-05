//! S106-003 real-module dispatch smoke.
//!
//! Ignored by default: exercises the reference cutover path with a REAL
//! compiled WASM module (core-search) loaded from the local plugins
//! directory. Run explicitly as gap-closure evidence:
//!
//! ```text
//! cargo test -p brainiak-api --test plugin_dispatch_real -- --ignored
//! ```
//!
//! The test copies the installed plugin into an isolated USERPROFILE so it
//! never depends on (or mutates) the developer's real ~/.brainiak state.

#![cfg(test)]

use std::path::PathBuf;

use brainiak_api::plugin_dispatch::{DispatchMode, dispatch_tool};

#[test]
#[ignore = "requires the core-search WASM plugin built via publish-registry.sh"]
fn dispatch_real_search_workspace_memory_module() {
    // Locate the installed plugin (registry build output or ~/.brainiak).
    let source = std::env::var("BRAINIAK_TEST_PLUGIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::home_dir()
                .expect("home dir")
                .join(".brainiak/plugins/core-search")
        });
    assert!(
        source.join("core-search.wasm").exists(),
        "plugin not found at {} — build it with publish-registry.sh in the \
         brainiak-official-plugins repo and copy it to ~/.brainiak/plugins/core-search",
        source.display()
    );

    // Isolated plugins dir via a temp USERPROFILE (discovery reads it first).
    let tmp = tempfile::tempdir().expect("tempdir");
    let profile = tmp.path().join("profile");
    let plugins = profile
        .join(".brainiak")
        .join("plugins")
        .join("core-search");
    std::fs::create_dir_all(&plugins).expect("create plugins dir");
    std::fs::copy(
        source.join("core-search.wasm"),
        plugins.join("core-search.wasm"),
    )
    .expect("copy wasm");
    std::fs::copy(source.join("manifest.json"), plugins.join("manifest.json"))
        .expect("copy manifest");

    // SAFETY: single-threaded test process; the env var scopes plugin
    // discovery to the temp profile for the duration of this test.
    unsafe {
        std::env::set_var("USERPROFILE", &profile);
    }

    // Seed a minimal DB with the table the module's SQL expects.
    let db = tmp.path().join("mem.db");
    {
        let conn = rusqlite::Connection::open(&db).expect("open db");
        conn.execute_batch(
            "CREATE TABLE episodes (
                 id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 summary TEXT NOT NULL,
                 workspace_id TEXT NOT NULL
             );
             INSERT INTO episodes (id, title, summary, workspace_id) VALUES
                 ('ep-1', 'Brainiak memory cutover', 'the memory module executed the dispatch', 'ws-smoke'),
                 ('ep-2', 'Unrelated gardening note', 'tomatoes and basil', 'ws-smoke');",
        )
        .expect("seed db");
    }

    // Probe the storage bridge directly to isolate any layer mismatch.
    {
        use brainiak_plugins::StorageHandle;
        let h = StorageHandle::from_path(db.to_str().unwrap()).expect("handle");
        let rows = h
            .query_json(
                "SELECT id, title || ' ' || summary AS text FROM episodes WHERE workspace_id = ?1",
                &[serde_json::json!("ws-smoke")],
                &["episodes".to_string()],
            )
            .expect("probe query");
        println!("PROBE_ROWS: {rows:#?}");
        assert!(!rows.is_empty(), "storage bridge returned no rows");
    }

    let out = dispatch_tool(
        &db,
        tmp.path(),
        "ws-smoke",
        "search_workspace_memory",
        serde_json::json!({ "query": "memory dispatch" }),
        DispatchMode::ModuleFirst,
        // Grant consent for the smoke: the S89-003 gate reads
        // plugin_consent:<name> from the injected config getter.
        &|k: &str| {
            if k == "plugin_consent:core-search" {
                Some("1".to_string())
            } else {
                None
            }
        },
    )
    .expect("module dispatch must succeed with the real plugin installed");

    // The module contract returns ranked {id, score} pairs: the seeded
    // episode must be the top BM25 result (and the unrelated one absent).
    let results = out
        .get("output")
        .and_then(|o| o.get("results"))
        .and_then(|r| r.as_array())
        .expect("results array");
    let top = results
        .first()
        .and_then(|r| r.get("id"))
        .and_then(|v| v.as_str())
        .expect("top result id");
    assert_eq!(top, "ep-1", "module output: {out}");
    assert!(
        results.len() == 1,
        "the unrelated episode must not rank, got: {out}"
    );
    println!("MODULE_DISPATCH_OUTPUT: {out:#}");
}
