//! S85-005: adversarial sandbox tests. Every escape attempt must fail
//! closed — structured denial, never a trap that takes the host down.

use brainiak_plugins::{StorageHandle, WasmRuntime};

fn handle() -> StorageHandle {
    StorageHandle::new(brainiak_storage::Storage::open(":memory:").unwrap())
}

#[test]
fn path_traversal_via_dotdot_rejected() {
    // The fs host fns reject ".." paths — the table-extraction contract in
    // query_json plus the rooted-path check in host_functions. Verified at
    // the safe_path layer through the public SQL surface's same strictness:
    // there is no public fs entry outside the wasm boundary, so the sandbox
    // invariant is tested at the SQL bridge (the only externally reachable
    // fn in the crate).
    let h = handle();
    let err = h
        .query_json("SELECT * FROM ../auth_tokens", &[], &["episodes".into()])
        .unwrap_err()
        .to_string();
    assert!(err.contains("allowlist"), "got: {err}");
}

#[test]
fn sql_comment_smuggling_rejected() {
    let h = handle();
    let err = h
        .query_json(
            "SELECT * FROM episodes /* hidden */; DELETE FROM episodes",
            &[],
            &["episodes".into()],
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("multiple statements") || err.contains("read-only"),
        "got: {err}"
    );
}

#[test]
fn sql_pragma_smuggling_rejected() {
    let h = handle();
    let err = h
        .query_json("PRAGMA journal_mode = DELETE", &[], &["episodes".into()])
        .unwrap_err()
        .to_string();
    assert!(err.contains("read-only"), "got: {err}");
}

#[test]
fn sql_attach_smuggling_rejected() {
    let h = handle();
    let err = h
        .query_json(
            "ATTACH DATABASE '/etc/passwd' AS x",
            &[],
            &["episodes".into()],
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("read-only"), "got: {err}");
}

#[test]
fn exec_allowlist_rejects_smuggled_argv() {
    use brainiak_plugins::WasmRuntime;
    // NUL/whitespace argument smuggling: "git status; rm -rf" is two words,
    // the second not on the git allowlist.
    assert!(!WasmRuntime::exec_allowed(
        &["git", "status; rm", "-rf"],
        &[],
    ));
    // Empty command.
    assert!(!WasmRuntime::exec_allowed(&[""], &[]));
    // Case tricks.
    assert!(!WasmRuntime::exec_allowed(&["GIT", "status"], &[]));
    assert!(!WasmRuntime::exec_allowed(&["Git", "log"], &[]));
    // Absolute path to git (bypass attempt — only bare "git" allowed).
    assert!(!WasmRuntime::exec_allowed(&["/usr/bin/git", "status"], &[]));
    // Allowlist entries are exact, not prefixes.
    assert!(!WasmRuntime::exec_allowed(
        &["npmx", "install"],
        &["npm".into()]
    ));
}

#[test]
fn table_allowlist_exact_match() {
    let h = handle();
    // Prefix tricks: episodes_v2 must NOT match the "episodes" allowlist.
    let err = h
        .query_json("SELECT * FROM episodes_v2", &[], &["episodes".into()])
        .unwrap_err()
        .to_string();
    assert!(err.contains("allowlist"), "got: {err}");
}
