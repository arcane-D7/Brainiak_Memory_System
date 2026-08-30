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
///   - go build / go vet / go test
///   - pylint / mypy / ruff (Python)
///   - javac / maven (Java)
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
        "go" | "go_build" | "go_vet" | "go_test" => {
            diagnostics.extend(parse_go_diagnostics(&cleaned));
        }
        "pylint" | "mypy" | "ruff" | "python" => {
            diagnostics.extend(parse_python_diagnostics(&cleaned));
        }
        "javac" | "maven" | "java" => {
            diagnostics.extend(parse_java_diagnostics(&cleaned));
        }
        _ => {
            // Best-effort: try all parsers in order.
            diagnostics.extend(parse_cargo_diagnostics(&cleaned));
            if diagnostics.is_empty() {
                diagnostics.extend(parse_tsc_diagnostics(&cleaned));
            }
            if diagnostics.is_empty() {
                diagnostics.extend(parse_eslint_diagnostics(&cleaned));
            }
            if diagnostics.is_empty() {
                diagnostics.extend(parse_go_diagnostics(&cleaned));
            }
            if diagnostics.is_empty() {
                diagnostics.extend(parse_python_diagnostics(&cleaned));
            }
            if diagnostics.is_empty() {
                diagnostics.extend(parse_java_diagnostics(&cleaned));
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
    } else if output.contains(".go:")
        || output.contains("go: ")
        || output.contains("# go test")
        || output.contains("PASS")
        || output.contains("FAIL\t")
    {
        "go"
    } else if output.contains("pylint")
        || output.contains("mypy")
        || output.contains("ruff")
        || output.contains(".py:")
    {
        "python"
    } else if output.contains("javac")
        || output.contains("maven")
        || output.contains("BUILD FAILURE")
        || output.contains(".java:")
    {
        "java"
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
    // Summary footers ("warning: N warnings emitted", "error: could not
    // compile") carry no location and no actionable message; they are
    // build-metadata lines, not diagnostics.
    let is_summary_footer = |message: &str| -> bool {
        (message.starts_with(|count: char| count.is_ascii_digit())
            || message.starts_with("could not compile"))
            && (message.contains(" warning")
                || message.contains(" error")
                || message.contains(" emitted"))
    };
    let location_re = regex::Regex::new(r"^\s*-->\s+(.+):(\d+):(\d+)")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());

    let lines: Vec<&str> = output.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if let Some(caps) = severity_re.captures(lines[i]) {
            let severity = caps[1].to_string();
            let code = caps.get(3).map(|m| m.as_str().to_string());
            let message = caps[4].trim().to_string();
            if is_summary_footer(&message) {
                i += 1;
                continue;
            }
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
            // Collect continuation lines until next diagnostic header.
            // Rust code-frame lines are dropped: source snippets (`NN |`),
            // decorative bars (`|`), location markers (`-->`), and the
            // header/help footer must never leak into the message, or the
            // structured fields get polluted with raw compiler framing.
            let mut msg_lines = vec![message.clone()];
            i += 1;
            while i < lines.len() {
                let line = lines[i];
                if severity_re.is_match(line) {
                    break; // Next diagnostic
                }
                if is_frame_line(line) {
                    i += 1;
                    continue;
                }
                let trimmed = line.trim();
                if !trimmed.is_empty() {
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

/// Rust code-frame lines to drop from diagnostic messages.
///
/// These carry the location visually but duplicate what the structured
/// `file`/`line`/`column` fields already hold, so letting them into
/// `message` pollutes machine-readable output with compiler framing.
fn is_frame_line(line: &str) -> bool {
    let trimmed = line.trim();
    // Source snippet: `10 |     foo.nonexistent();`
    if let Some((digits, rest)) = trimmed.split_once('|') {
        return digits.trim().chars().all(|c| c.is_ascii_digit()) && !rest.is_empty();
    }
    // Decorative bars, location marker, note/help footer, build noise.
    trimmed.starts_with('|')
        || trimmed.starts_with("-->")
        || trimmed.starts_with("---")
        || trimmed.starts_with("= note")
        || trimmed.starts_with("= help")
        || trimmed.starts_with("= warning")
        || trimmed.starts_with("Compiling ")
        || trimmed.starts_with("Checking ")
        || trimmed.starts_with("Finished ")
        || trimmed.starts_with("error: could not compile")
        || trimmed.starts_with("warning: could not compile")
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
// Go compiler/linter output parser (QT-6104)
// ---------------------------------------------------------------------------

/// Parse Go compiler, `go vet`, and `go test` output.
///
/// Go format: `file:line:col: message` or `file:line: message`
fn parse_go_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    let mut results = Vec::new();
    // Match: file:line:col: message  OR  file:line: message
    let re_col = regex::Regex::new(r"^(.+):(\d+):(\d+):\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    let re_nocol = regex::Regex::new(r"^(.+):(\d+):\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());

    for line in output.lines() {
        // Skip go test status lines (PASS, FAIL, ok, ---)
        let trimmed = line.trim();
        if trimmed.starts_with("PASS")
            || trimmed.starts_with("FAIL\t")
            || trimmed.starts_with("ok\t")
            || trimmed.starts_with("---")
        {
            continue;
        }

        if let Some(caps) = re_col.captures(line) {
            let message = caps[4].trim().to_string();
            let severity = if message.contains("error") {
                "error"
            } else if message.contains("warning") {
                "warning"
            } else {
                "info"
            };
            results.push(CompilerDiagnostic {
                file: Some(caps[1].to_string()),
                line: caps[2].parse().ok(),
                column: caps[3].parse().ok(),
                severity: severity.to_string(),
                message,
                code: None,
            });
        } else if let Some(caps) = re_nocol.captures(line) {
            // Only match if the file part looks like a path (contains .go or /)
            let file_part = &caps[1];
            if file_part.contains(".go") || file_part.contains('/') || file_part.contains('\\') {
                let message = caps[3].trim().to_string();
                let severity = if message.contains("error") {
                    "error"
                } else if message.contains("warning") {
                    "warning"
                } else {
                    "info"
                };
                results.push(CompilerDiagnostic {
                    file: Some(caps[1].to_string()),
                    line: caps[2].parse().ok(),
                    column: None,
                    severity: severity.to_string(),
                    message,
                    code: None,
                });
            }
        }
    }
    results
}

// ---------------------------------------------------------------------------
// Python linter output parser (QT-6104)
// ---------------------------------------------------------------------------

/// Parse pylint, mypy, and ruff output.
///
/// pylint: `file:line: message`
/// mypy: `file:line: error: message`
/// ruff: `file:line:col: code message`
fn parse_python_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    let mut results = Vec::new();

    // ruff format: file:line:col: code message
    let ruff_re = regex::Regex::new(r"^(.+):(\d+):(\d+):\s*([A-Z]\d+)\s+(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    // mypy format: file:line: error: message  (or warning, note)
    let mypy_re = regex::Regex::new(r"^(.+):(\d+):\s*(error|warning|note):\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    // pylint format: file:line: message
    let pylint_re = regex::Regex::new(r"^(.+):(\d+):\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());

    for line in output.lines() {
        if let Some(caps) = ruff_re.captures(line) {
            results.push(CompilerDiagnostic {
                file: Some(caps[1].to_string()),
                line: caps[2].parse().ok(),
                column: caps[3].parse().ok(),
                severity: "warning".to_string(),
                message: caps[5].trim().to_string(),
                code: Some(caps[4].to_string()),
            });
        } else if let Some(caps) = mypy_re.captures(line) {
            results.push(CompilerDiagnostic {
                file: Some(caps[1].to_string()),
                line: caps[2].parse().ok(),
                column: None,
                severity: caps[3].to_string(),
                message: caps[4].trim().to_string(),
                code: None,
            });
        } else if let Some(caps) = pylint_re.captures(line) {
            // Only match if the file part looks like a Python file
            let file_part = &caps[1];
            if file_part.contains(".py") {
                let message = caps[3].trim().to_string();
                let severity = if message.starts_with("E") {
                    "error"
                } else if message.starts_with("W") {
                    "warning"
                } else {
                    "info"
                };
                results.push(CompilerDiagnostic {
                    file: Some(caps[1].to_string()),
                    line: caps[2].parse().ok(),
                    column: None,
                    severity: severity.to_string(),
                    message,
                    code: None,
                });
            }
        }
    }
    results
}

// ---------------------------------------------------------------------------
// Java compiler output parser (QT-6104)
// ---------------------------------------------------------------------------

/// Parse javac and Maven output.
///
/// javac: `file:line: error: message`
/// maven: `[ERROR] file:line: error: message` or `BUILD FAILURE`
fn parse_java_diagnostics(output: &str) -> Vec<CompilerDiagnostic> {
    let mut results = Vec::new();

    // javac format: file:line: error: message  (or warning)
    let javac_re = regex::Regex::new(r"^(.+):(\d+):\s*(error|warning):\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());
    // maven format: [ERROR] file:line: error: message
    let maven_re = regex::Regex::new(r"^\[ERROR\]\s*(.+):(\d+):\s*(.+)$")
        .unwrap_or_else(|_| regex::Regex::new(r"$^").unwrap());

    for line in output.lines() {
        if let Some(caps) = javac_re.captures(line) {
            results.push(CompilerDiagnostic {
                file: Some(caps[1].to_string()),
                line: caps[2].parse().ok(),
                column: None,
                severity: caps[3].to_string(),
                message: caps[4].trim().to_string(),
                code: None,
            });
        } else if let Some(caps) = maven_re.captures(line) {
            results.push(CompilerDiagnostic {
                file: Some(caps[1].to_string()),
                line: caps[2].parse().ok(),
                column: None,
                severity: "error".to_string(),
                message: caps[3].trim().to_string(),
                code: None,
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

    // ── QT-6104: Go / Python / Java parser tests ────────────────────────

    #[test]
    fn parse_go_compiler_finds_diagnostic() {
        let raw = "main.go:10:3: undefined: foo";
        let diags = parse_go_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("main.go".to_string()));
        assert_eq!(diags[0].line, Some(10));
        assert_eq!(diags[0].column, Some(3));
        assert!(diags[0].message.contains("undefined"));
    }

    #[test]
    fn parse_go_vet_no_column() {
        let raw = "src/main.go:42: missing argument";
        let diags = parse_go_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("src/main.go".to_string()));
        assert_eq!(diags[0].line, Some(42));
        assert!(diags[0].column.is_none());
    }

    #[test]
    fn parse_go_skips_test_status_lines() {
        let raw = "main.go:5:3: error here\nPASS\nok\texample/pkg\t0.001s";
        let diags = parse_go_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, Some(5));
    }

    #[test]
    fn parse_ruff_finds_diagnostic() {
        let raw = "src/main.py:10:5: E501 line too long";
        let diags = parse_python_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("src/main.py".to_string()));
        assert_eq!(diags[0].line, Some(10));
        assert_eq!(diags[0].column, Some(5));
        assert_eq!(diags[0].code, Some("E501".to_string()));
    }

    #[test]
    fn parse_mypy_finds_diagnostic() {
        let raw = "src/main.py:42: error: Incompatible types (assignment)";
        let diags = parse_python_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("src/main.py".to_string()));
        assert_eq!(diags[0].line, Some(42));
        assert_eq!(diags[0].severity, "error");
        assert!(diags[0].message.contains("Incompatible types"));
    }

    #[test]
    fn parse_pylint_finds_diagnostic() {
        let raw = "src/main.py:15: Unused import os";
        let diags = parse_python_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("src/main.py".to_string()));
        assert_eq!(diags[0].line, Some(15));
    }

    #[test]
    fn parse_javac_finds_diagnostic() {
        let raw = "src/Main.java:10: error: ';' expected";
        let diags = parse_java_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("src/Main.java".to_string()));
        assert_eq!(diags[0].line, Some(10));
        assert_eq!(diags[0].severity, "error");
        assert!(diags[0].message.contains("expected"));
    }

    #[test]
    fn parse_maven_finds_diagnostic() {
        let raw = "[ERROR] src/Main.java:25: cannot find symbol";
        let diags = parse_java_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].file, Some("src/Main.java".to_string()));
        assert_eq!(diags[0].line, Some(25));
        assert_eq!(diags[0].severity, "error");
    }

    #[test]
    fn detect_tool_identifies_go() {
        assert_eq!(detect_tool("main.go:10: error: something"), "go");
        assert_eq!(detect_tool("# go test"), "go");
    }

    #[test]
    fn detect_tool_identifies_python() {
        assert_eq!(detect_tool("src/main.py:10: some error"), "python");
        assert_eq!(detect_tool("pylint: error in file"), "python");
    }

    #[test]
    fn detect_tool_identifies_java() {
        assert_eq!(detect_tool("src/Main.java:10: error: something"), "java");
        assert_eq!(detect_tool("BUILD FAILURE"), "java");
    }

    // ── QT-AUDIT: regression tests for the v1 quality report finding ────
    // v1 report: "message contains the file path and line number as raw
    // text instead of being parsed into structured fields" — rustc code
    // frames were leaking into `message`.

    #[test]
    fn rust_code_frames_do_not_leak_into_message() {
        let raw = "\
error[E0599]: no method named `nonexistent` found for struct `Foo` in the current scope
   --> src/main.rs:10:5
    |
 10 |     foo.nonexistent();
    |         ^^^^^^^^^^^ method not found in `Foo`
";
        let diags = parse_cargo_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        let diag = &diags[0];
        assert_eq!(diag.file, Some("src/main.rs".to_string()));
        assert_eq!(diag.line, Some(10));
        assert_eq!(diag.column, Some(5));
        assert_eq!(diag.code, Some("E0599".to_string()));
        // The source line `10 |     foo.nonexistent();` must NOT appear.
        assert!(
            !diag.message.contains("foo.nonexistent()"),
            "code frame leaked into message: {}",
            diag.message
        );
        // Structured fields carry the location instead.
        assert!(diag.message.contains("no method named"));
        assert!(!diag.message.contains("-->"));
        assert!(!diag.message.contains("method not found in"));
    }

    #[test]
    fn build_noise_does_not_leak_into_message() {
        let raw = "\
   Compiling brainiak-cli v0.3.0
warning: function `bad_key` is never used
   --> crates/brainiak-gateway/src/security/encryption.rs:133:8
    |
133 |     fn bad_key() -> Vec<u8> {
    |     ^^^^^^^
    |
    = note: `#[warn(dead_code)]` on by default
warning: 1 warning emitted
";
        let diags = parse_cargo_diagnostics(raw);
        assert_eq!(diags.len(), 1);
        let diag = &diags[0];
        assert_eq!(
            diag.file,
            Some("crates/brainiak-gateway/src/security/encryption.rs".to_string())
        );
        assert_eq!(diag.line, Some(133));
        assert_eq!(diag.column, Some(8));
        assert!(
            !diag.message.contains("fn bad_key"),
            "code frame leaked into message: {}",
            diag.message
        );
        assert!(
            !diag.message.contains("dead_code"),
            "note leaked: {}",
            diag.message
        );
        assert!(
            !diag.message.contains("Compiling"),
            "build noise leaked: {}",
            diag.message
        );
        assert!(diag.message.contains("never used"));
    }

    #[test]
    fn multi_diagnostic_cargo_output_is_fully_structured() {
        let raw = "\
error[E0308]: mismatched types
  --> src/main.rs:42:13
    |
42  |     let x: i32 = \"hello\";

warning: unused variable `y`
  --> src/lib.rs:7:9
    |
7   |     let y = 5;
";
        let diags = parse_cargo_diagnostics(raw);
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, "error");
        assert_eq!(diags[0].file, Some("src/main.rs".to_string()));
        assert_eq!(diags[0].line, Some(42));
        assert_eq!(diags[1].severity, "warning");
        assert_eq!(diags[1].file, Some("src/lib.rs".to_string()));
        assert_eq!(diags[1].line, Some(7));
        for diag in &diags {
            assert!(
                !diag.message.contains(" --> "),
                "frame leaked: {}",
                diag.message
            );
        }
    }

    #[test]
    fn detect_tool_identifies_all_supported_tools() {
        assert_eq!(detect_tool("error[E0308]: x"), "cargo");
        assert_eq!(detect_tool("src/a.ts(1,1): error TS2322: x"), "tsc");
        // eslint output always contains the word 'eslint' in its summary
        // footer; a bare diagnostic line is ambiguous with ts and correctly
        // falls through to the best-effort parser chain.
        assert_eq!(
            detect_tool("eslint /p/file.ts\n  1:1  error  x  rule"),
            "eslint"
        );
        assert_eq!(detect_tool("main.go:10:3: undefined: foo"), "go");
        assert_eq!(detect_tool("src/a.py:1: error: x (mypy)"), "python");
        assert_eq!(detect_tool("BUILD FAILURE"), "java");
    }

    #[test]
    fn summary_footer_lines_are_not_diagnostics() {
        // "warning: N warnings emitted" is a summary, not a location-bearing
        // diagnostic; it should not produce a second entry.
        let raw = "\
warning: function `bad_key` is never used
   --> crates/gateway/src/security/encryption.rs:133:8
    |
133 |     fn bad_key() -> Vec<u8> {
    |
    = note: `#[warn(dead_code)]` on by default

warning: 1 warning emitted
";
        let diags = parse_cargo_diagnostics(raw);
        assert_eq!(diags.len(), 1, "summary line became a diagnostic");
        assert!(diags[0].message.contains("never used"));
        // The compiler message legitimately names the function; what must
        // never leak is the code frame line carrying the source text.
        assert!(!diags[0].message.contains("fn bad_key"));
        assert!(!diags[0].message.contains("dead_code"));
        assert_eq!(diags[0].line, Some(133));
    }
}
