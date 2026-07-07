//! Compiler output parsing tools.
//!
//! Handlers:
//!   - `parse_compiler_output` -- Turn raw compiler output into structured JSON diagnostics

use crate::get_str_param;
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use serde::{Deserialize, Serialize};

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

    // Auto-detect tool type if unknown
    let tool = if tool == "unknown" {
        detect_tool(&cleaned)
    } else {
        tool
    };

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

/// Auto-detect the compiler/linter tool from output content.
fn detect_tool(output: &str) -> &str {
    if output.contains("cargo") || output.contains("rustc") || output.contains("error[E") {
        "cargo"
    } else if output.contains("TS") && output.contains("error") {
        "tsc"
    } else if output.contains("eslint") {
        "eslint"
    } else {
        "unknown"
    }
}

fn strip_ansi(s: &str) -> String {
    // Strip all ANSI escape sequences: SGR, cursor movement, erase, etc.
    let re = regex::Regex::new(r"\x1B\[[0-9;?]*[a-zA-Z]")
        .unwrap_or_else(|_| regex::Regex::new(r"").unwrap());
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
            // Look ahead up to 3 lines for the location line (--> file:line:col)
            for offset in 1..=3 {
                if i + offset < lines.len() {
                    if let Some(loc_caps) = location_re.captures(lines[i + offset]) {
                        file = Some(loc_caps[1].to_string());
                        line = loc_caps[2].parse().ok();
                        column = loc_caps[3].parse().ok();
                        break;
                    }
                    // Stop if we hit another severity line
                    if severity_re.is_match(lines[i + offset]) {
                        break;
                    }
                }
            }
            // Collect continuation lines until next diagnostic header
            let mut msg_lines = vec![message.clone()];
            i += 1;
            while i < lines.len() {
                if severity_re.is_match(lines[i]) {
                    break; // Next diagnostic
                }
                let trimmed = lines[i].trim();
                if !trimmed.is_empty() && !trimmed.starts_with('|') && !trimmed.starts_with("-->") {
                    msg_lines.push(trimmed.to_string());
                }
                i += 1;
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
    fn parse_cargo_check_with_pipe_line() {
        let raw = r#"error[E0308]: mismatched types
   --> src/main.rs:42:13
    |
42  |     let x: i32 = "hello";
    |                   -------
    |                   |
    |                   expected `i32`, found `&str`
"#;
        let diags = parse_cargo_diagnostics(raw);
        assert!(!diags.is_empty(), "should find cargo diagnostic");
        assert_eq!(diags[0].severity, "error");
        assert_eq!(diags[0].code, Some("E0308".to_string()));
        assert_eq!(diags[0].file, Some("src/main.rs".to_string()));
        assert_eq!(diags[0].line, Some(42));
        assert_eq!(diags[0].column, Some(13));
        assert!(diags[0].message.contains("mismatched types"));
    }

    #[test]
    fn detect_tool_identifies_cargo() {
        assert_eq!(
            detect_tool("cargo check error[E0308]: mismatched types"),
            "cargo"
        );
        assert_eq!(detect_tool("error[E0308]: something"), "cargo");
        assert_eq!(detect_tool("some random text"), "unknown");
    }

    #[test]
    fn strip_ansi_removes_all_escape_sequences() {
        let raw = "\x1B[31merror\x1B[0m: \x1B[1;33msomething\x1B[0m";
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
