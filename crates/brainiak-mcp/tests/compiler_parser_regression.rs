// End-to-end reproduction of the v1 quality report finding: the raw cargo
// output from `audits/mcp-test-raw-outputs-v3.json` must now parse into
// fully structured diagnostics with no code-frame leakage.
use brainiak_core::ToolRequest;
use brainiak_mcp::tools::tasks::parse_compiler_output_tool;

fn to_response(resp: brainiak_core::ToolResponse) -> brainiak_core::ToolResponse {
    resp
}

#[test]
fn v1_report_input_now_parses_cleanly() {
    let raw = "\
   Compiling brainiak-cli v0.3.0 (C:\\Users\\mafsc\\Documents\\Projects\\Brainiak_Memory_System\\apps\\cli)
warning: function `bad_key` is never used
   --> crates\\brainiak-gateway\\src\\security\\encryption.rs:133:8
    |
133 |     fn bad_key() -> Vec<u8> {
    |     ^^^^^^^
    |
    = note: `#[warn(dead_code)]` on by default

error[E0599]: no method named `nonexistent` found for struct `Foo` in the current scope
  --> src/main.rs:10:5
    |
 10 |     foo.nonexistent();
    |         ^^^^^^^^^^^ method not found in `Foo`

warning: 1 warning emitted
error: could not compile `brainiak-mcp` (lib) due to 1 previous error
";
    let request = ToolRequest {
        workspace_id: "ws".to_string(),
        project_id: None,
        tool: "parse_compiler_output".to_string(),
        args: serde_json::json!({ "output": raw }),
        request_id: "audit-repro".to_string(),
    };
    let resp = to_response(parse_compiler_output_tool(&request).expect("tool must run"));
    assert!(resp.ok);
    assert_eq!(resp.output["tool"], "cargo");
    let diags = resp.output["diagnostics"].as_array().unwrap();
    assert_eq!(diags.len(), 2, "summary footer must not be a diagnostic");

    let bad_key = &diags[0];
    assert_eq!(bad_key["severity"], "warning");
    assert_eq!(
        bad_key["file"],
        "crates\\brainiak-gateway\\src\\security\\encryption.rs"
    );
    assert_eq!(bad_key["line"], 133);
    assert_eq!(bad_key["column"], 8);
    let msg = bad_key["message"].as_str().unwrap();
    assert!(msg.contains("never used"));
    assert!(!msg.contains("fn bad_key"), "code frame leaked: {msg}");
    assert!(!msg.contains("133 |"), "code frame leaked: {msg}");
    assert!(!msg.contains("dead_code"), "note leaked: {msg}");
    assert!(!msg.contains("Compiling"), "build noise leaked: {msg}");

    let e0599 = &diags[1];
    assert_eq!(e0599["severity"], "error");
    assert_eq!(e0599["file"], "src/main.rs");
    assert_eq!(e0599["line"], 10);
    assert_eq!(e0599["column"], 5);
    assert_eq!(e0599["code"], "E0599");
    let msg = e0599["message"].as_str().unwrap();
    assert!(msg.contains("no method named"));
    assert!(
        !msg.contains("foo.nonexistent()"),
        "code frame leaked: {msg}"
    );
    assert!(!msg.contains(" --> "), "location leaked: {msg}");
}
