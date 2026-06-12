//! Task and policy tools.
//!
//! Handlers:
//!   - `run_task`            -- Execute a sandboxed task after policy evaluation
//!   - `list_allowed_tasks`  -- List built-in and custom tasks available

use crate::utils::{default_db_path, load_workspace_policy_from_storage};
use crate::{get_str_param, utils};
use anyhow::Result;
use brainiak_audit::{append_event, append_event_db};
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_memory::{record_event, record_event_db};
use brainiak_policy::evaluate_task;
use brainiak_sandbox::run_task_with_custom;
use serde::{Deserialize, Serialize};

/// `run_task` -- Execute a sandboxed task after policy evaluation.
pub fn run_task_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    let task_id = get_str_param(request, "task_id")?;
    let args = request
        .args
        .get("args")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(utils::default_db_path);
    let cwd = request
        .args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            brainiak_storage::Storage::open(&db_path)
                .and_then(|s| s.resolve_workspace_root(&request.workspace_id))
                .unwrap_or_else(|_| {
                    std::env::current_dir()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|_| ".".to_string())
                })
        });
    let memory_path = request
        .args
        .get("memory_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| utils::default_memory_path(&request.workspace_id));
    let audit_path = request
        .args
        .get("audit_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(utils::default_audit_path);

    // Load custom tasks from storage so users can extend the built-in list.
    let custom_tasks = (|| -> Result<Vec<brainiak_sandbox::CustomTask>> {
        let storage = brainiak_storage::Storage::open(&db_path)?;
        storage.load_custom_tasks(&request.workspace_id)
    })()
    .unwrap_or_default();

    // Load actual per-workspace policy from SQLite, fall back to default.
    let policy = utils::load_workspace_policy_from_storage(&db_path, &request.workspace_id);
    let decision = evaluate_task(task_id, &args.to_string(), &policy);
    if !matches!(decision.decision, brainiak_core::PolicyDecisionKind::Allow) {
        if let Err(e) = append_event_db(
            &db_path,
            "task_denied",
            &request.workspace_id,
            &decision.reason,
            "mcp",
            "deny",
        ) {
            eprintln!("audit WARN: failed to log task_denied: {}", e);
        }
        if let Err(e) = append_event(
            &audit_path,
            "task_denied",
            &request.workspace_id,
            &decision.reason,
        ) {
            eprintln!("audit WARN: failed to flat-file log task_denied: {}", e);
        }
        if let Err(e) = record_event(
            &memory_path,
            &request.workspace_id,
            "security.denied",
            serde_json::json!({"task": task_id}),
        ) {
            eprintln!("audit WARN: failed to record security.denied: {}", e);
        }
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({"decision": decision}),
        });
    }
    let result = run_task_with_custom(task_id, &args, &cwd, &custom_tasks)?;
    if let Err(e) = append_event_db(
        &db_path,
        "task_executed",
        &request.workspace_id,
        task_id,
        "mcp",
        "allow",
    ) {
        eprintln!("audit WARN: failed to log task_executed: {}", e);
    }
    if let Err(e) = append_event(&audit_path, "task_executed", &request.workspace_id, task_id) {
        eprintln!("audit WARN: failed to flat-file log task_executed: {}", e);
    }
    if let Err(e) = record_event_db(
        &db_path,
        &request.workspace_id,
        resolved_project_id,
        "task.executed",
        "mcp",
        serde_json::json!({"task": task_id, "status": result.status}),
        "internal",
    ) {
        eprintln!("audit WARN: failed to record task.executed: {}", e);
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::to_value(result)?,
    })
}

/// `list_allowed_tasks` -- List built-in and custom tasks available.
pub fn list_allowed_tasks_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(default_db_path);
    let _policy = load_workspace_policy_from_storage(&db_path, &request.workspace_id);
    let builtin = vec![
        serde_json::json!({"id": "lint", "description": "Run linter", "requires_approval": false}),
        serde_json::json!({"id": "test", "description": "Run tests", "requires_approval": false}),
        serde_json::json!({"id": "build", "description": "Build project", "requires_approval": false}),
        serde_json::json!({"id": "format", "description": "Format code", "requires_approval": false}),
        serde_json::json!({"id": "audit", "description": "Run security audit", "requires_approval": true}),
    ];
    let custom_tasks =
        brainiak_storage::Storage::open(&db_path)?.load_custom_tasks(&request.workspace_id)?;
    let mut all = builtin;
    for ct in custom_tasks {
        all.push(serde_json::json!({"id": ct.id, "description": format!("Custom task: {}", ct.command), "requires_approval": false}));
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({"tasks": all}),
    })
}

// ---------------------------------------------------------------------------
// Sprint 18.4 — Self-Healing JSON Parsers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilerDiagnostic {
    pub severity: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
    pub code: Option<String>,
}

/// `parse_compiler_output` — Turn raw compiler / linter / test output into
/// structured JSON diagnostics.
///
/// Supports:
///   - cargo check / cargo clippy / cargo test
///   - npm / pnpm typecheck (tsc)
///   - eslint
///
/// If the output cannot be parsed, it is returned wrapped in a generic
/// diagnostic so no data is lost.
pub fn parse_compiler_output_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let raw = get_str_param(request, "output")?;
    let tool = request
        .args
        .get("tool")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    // Strip ANSI escape codes before parsing.
    let cleaned = strip_ansi(raw);
    let mut diagnostics: Vec<CompilerDiagnostic> = Vec::new();

    match tool {
        "cargo_check" | "cargo_clippy" | "cargo_test" | "cargo" => {
            diagnostics.extend(parse_cargo_diagnostics(&cleaned));
        }
        "tsc" | "npm" | "pnpm" | "typecheck" => {
            diagnostics.extend(parse_tsc_diagnostics(&cleaned));
        }
        "eslint" => {
            diagnostics.extend(parse_eslint_diagnostics(&cleaned));
        }
        _ => {
            // Best-effort: try cargo parser first, then tsc, then eslint.
            diagnostics.extend(parse_cargo_diagnostics(&cleaned));
            if diagnostics.is_empty() {
                diagnostics.extend(parse_tsc_diagnostics(&cleaned));
            }
            if diagnostics.is_empty() {
                diagnostics.extend(parse_eslint_diagnostics(&cleaned));
            }
        }
    }

    // Fallback: if nothing parsed, wrap raw output in a generic diagnostic.
    if diagnostics.is_empty() && !cleaned.trim().is_empty() {
        diagnostics.push(CompilerDiagnostic {
            severity: "info".to_string(),
            file: None,
            line: None,
            column: None,
            message: cleaned.trim().to_string(),
            code: None,
        });
    }

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "tool": tool,
            "diagnostics": diagnostics,
            "count": diagnostics.len(),
        }),
    })
}

fn strip_ansi(s: &str) -> String {
    // Quick ANSI strip: remove ESC[...m sequences.
    let re =
        regex::Regex::new(r"\x1B\[[0-9;]*m").unwrap_or_else(|_| regex::Regex::new(r"").unwrap());
    re.replace_all(s, "").to_string()
}

fn parse_cargo_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    let mut results = Vec::new();
    // Match lines like:
    // error[E0308]: mismatched types
    //   --> src/main.rs:42:13
    //    |
    // 42 |     let x: i32 = "hello";
    //    |                  -------
    //    |                  |
    //    |                  expected `i32`, found `&str`
    let severity_re = regex::Regex::new(r"^(error|warning|note|help)(\[([^\]]+)\])?:\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    let location_re = regex::Regex::new(r"^\s*-->\s+(.+):(\d+):(\d+)")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());

    let lines: Vec<&str> = output.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if let Some(caps) = severity_re.captures(lines[i]) {
            let severity = caps[1].to_string();
            let code = caps.get(3).map(|m| m.as_str().to_string());
            let message = caps[4].trim().to_string();
            let mut file: Option<String> = None;
            let mut line: Option<usize> = None;
            let mut column: Option<usize> = None;
            // Look ahead for location line
            if i + 1 < lines.len()
                && let Some(loc_caps) = location_re.captures(lines[i + 1])
            {
                file = Some(loc_caps[1].to_string());
                line = loc_caps[2].parse().ok();
                column = loc_caps[3].parse().ok();
            }
            // Collect multi-line message (lines starting with spaces or |)
            let mut msg_lines = vec![message.clone()];
            i += 2;
            while i < lines.len()
                && (lines[i].trim().is_empty()
                    || lines[i].starts_with(' ')
                    || lines[i].starts_with('|'))
            {
                if !lines[i].trim().is_empty() && !lines[i].trim().starts_with("|") {
                    msg_lines.push(lines[i].trim().to_string());
                }
                i += 1;
                // Stop if we hit the next diagnostic header
                if i < lines.len() && severity_re.is_match(lines[i]) {
                    break;
                }
            }
            results.push(CompilerDiagnostic {
                severity: severity.to_lowercase(),
                file,
                line,
                column,
                message: msg_lines.join(" "),
                code,
            });
            continue;
        }
        i += 1;
    }
    results
}

fn parse_tsc_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    let mut results = Vec::new();
    // Match lines like:
    // src/main.ts(42,13): error TS2345: Argument of type 'string' is not assignable to parameter of type 'number'.
    let re =
        regex::Regex::new(r"^(.+)\((\d+),(\d+)\):\s*(error|warning)\s+([A-Za-z0-9]+):\s*(.+)$")
            .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    for line in output.lines() {
        if let Some(caps) = re.captures(line) {
            results.push(CompilerDiagnostic {
                file: Some(caps[1].to_string()),
                line: caps[2].parse().ok(),
                column: caps[3].parse().ok(),
                severity: caps[4].to_string().to_lowercase(),
                code: Some(caps[5].to_string()),
                message: caps[6].trim().to_string(),
            });
        }
    }
    results
}

fn parse_eslint_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    let mut results = Vec::new();
    // Match lines like:
    // /path/to/file.ts
    //   42:13  warning  Some message  rule-name
    //   43:1   error    Another msg   another-rule
    let file_re = regex::Regex::new(r"^(.+\.(ts|tsx|js|jsx|mjs|cjs))$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    let diag_re = regex::Regex::new(r"^\s*(\d+):(\d+)\s+(error|warning|info)\s+(.+?)\s+(\S+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());

    let lines: Vec<&str> = output.lines().collect();
    let mut current_file: Option<String> = None;
    for line in lines {
        if let Some(caps) = file_re.captures(line) {
            current_file = Some(caps[1].to_string());
            continue;
        }
        if let Some(caps) = diag_re.captures(line) {
            results.push(CompilerDiagnostic {
                file: current_file.clone(),
                line: caps[1].parse().ok(),
                column: caps[2].parse().ok(),
                severity: caps[3].to_string().to_lowercase(),
                message: caps[4].trim().to_string(),
                code: Some(caps[5].to_string()),
            });
        }
    }
    results
}

// ---------------------------------------------------------------------------
// Tests — Sprint 18.4
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cargo_check_finds_diagnostic() {
        let raw = r#"error[E0308]: mismatched types
  --> src/main.rs:42:13
   |
42 |     let x: i32 = "hello";
   |
"#;
        let diags = parse_cargo_diagnostics(raw);
        assert!(!diags.is_empty(), "should find cargo diagnostic");
        assert_eq!(diags[0].severity, "error");
        assert_eq!(diags[0].code, Some("E0308".to_string()));
        assert!(diags[0].message.contains("mismatched types"));
        assert_eq!(diags[0].file, Some("src/main.rs".to_string()));
        assert_eq!(diags[0].line, Some(42));
        assert_eq!(diags[0].column, Some(13));
    }

    #[test]
    fn parse_tsc_finds_diagnostic() {
        let raw = "src/main.ts(42,13): error TS2345: Argument of type 'string' is not assignable to parameter of type 'number'.";
        let diags = parse_tsc_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, "error");
        assert_eq!(diags[0].code, Some("TS2345".to_string()));
        assert_eq!(diags[0].file, Some("src/main.ts".to_string()));
        assert_eq!(diags[0].line, Some(42));
        assert_eq!(diags[0].column, Some(13));
    }

    #[test]
    fn parse_eslint_finds_diagnostic() {
        let raw = r#"/path/to/file.ts
  42:13  warning  Some message  rule-name
  43:1   error    Another msg   another-rule
"#;
        let diags = parse_eslint_diagnostics(raw);
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, "warning");
        assert_eq!(diags[1].severity, "error");
        assert_eq!(diags[0].file, Some("/path/to/file.ts".to_string()));
        assert_eq!(diags[0].line, Some(42));
    }

    #[test]
    fn strip_ansi_removes_escape_codes() {
        let raw = "\x1B[31merror\x1B[0m: something";
        assert_eq!(strip_ansi(raw), "error: something");
    }

    #[test]
    fn parse_unknown_tool_returns_fallback() {
        let request = ToolRequest {
            workspace_id: "ws".to_string(),
            project_id: None,
            tool: "parse_compiler_output".to_string(),
            args: serde_json::json!({"output": "some random text", "tool": "unknown"}),
            request_id: "r1".to_string(),
        };
        let resp = parse_compiler_output_tool(&request).unwrap();
        assert!(resp.ok);
        assert_eq!(resp.output["tool"], "unknown");
        let diags = resp.output["diagnostics"].as_array().unwrap();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0]["severity"], "info");
        assert_eq!(diags[0]["message"], "some random text");
    }
}
