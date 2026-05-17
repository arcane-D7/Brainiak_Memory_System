//! MCP tool implementations for the Brainiak context engine.
//!
//! Provides concrete implementations of the 6 core MCP tools:
//!
//! | Tool | Description |
//! |------|-------------|
//! | `find_symbol`        | Locate a symbol across indexed files |
//! | `find_file_by_intent`| Score and rank files for a natural-language intent |
//! | `search_workspace`   | Text / regex search across workspace roots |
//! | `get_related_tests`  | Find test files related to a given source file |
//!
//! `prepare_context_pack` and `run_task` are handled by `brainiak-mcp` and
//! `brainiak-sandbox` respectively; the tools here are the workspace-query tools.
//!
//! All tools receive a [`ToolInput`] and return a [`ToolOutput`] (JSON-valued).
//! They never execute side-effects — they are pure read operations.

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::path::Path;
use walkdir::WalkDir;

// ---------------------------------------------------------------------------
// Public surface
// ---------------------------------------------------------------------------

/// Input to any tool call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInput {
    /// Tool name, e.g. `"find_symbol"`.
    pub tool: String,
    /// Workspace roots to search. May be empty for tools that don't need them.
    pub workspace_roots: Vec<String>,
    /// Tool-specific parameters.
    pub params: serde_json::Value,
}

/// Output from any tool call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    pub tool: String,
    pub ok: bool,
    pub data: serde_json::Value,
    pub error: Option<String>,
}

impl ToolOutput {
    fn success(tool: &str, data: serde_json::Value) -> Self {
        ToolOutput {
            tool: tool.to_string(),
            ok: true,
            data,
            error: None,
        }
    }
    fn failure(tool: &str, e: anyhow::Error) -> Self {
        ToolOutput {
            tool: tool.to_string(),
            ok: false,
            data: serde_json::Value::Null,
            error: Some(e.to_string()),
        }
    }
}

/// Dispatch a tool call by name.
pub fn dispatch(input: &ToolInput) -> ToolOutput {
    let result = match input.tool.as_str() {
        "find_symbol" => find_symbol(input),
        "find_file_by_intent" => find_file_by_intent(input),
        "search_workspace" => search_workspace(input),
        "get_related_tests" => get_related_tests(input),
        other => Err(anyhow!("Unknown tool: {other}")),
    };
    match result {
        Ok(data) => ToolOutput::success(&input.tool, data),
        Err(e) => ToolOutput::failure(&input.tool, e),
    }
}

// ---------------------------------------------------------------------------
// Tool: find_symbol
// ---------------------------------------------------------------------------
// Params: { "symbol": "MyStruct", "kind": "fn|struct|class|any" (optional) }

fn find_symbol(input: &ToolInput) -> Result<serde_json::Value> {
    let symbol = input
        .params
        .get("symbol")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing param: symbol"))?;

    let kind_filter = input
        .params
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("any");

    // Language-agnostic declaration prefixes
    let prefixes: Vec<&str> = match kind_filter {
        "fn" => vec!["fn ", "def ", "function ", "func "],
        "struct" => vec!["struct ", "interface ", "type "],
        "class" => vec!["class ", "struct "],
        _ => vec![
            "fn ",
            "def ",
            "function ",
            "func ",
            "struct ",
            "class ",
            "interface ",
            "type ",
            "const ",
            "let ",
            "var ",
        ],
    };

    let mut hits: Vec<serde_json::Value> = Vec::new();

    'outer: for root in &input.workspace_roots {
        for entry in walkdir_files(root) {
            let path = entry.path().to_owned();
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };

            for (line_no, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                let matched = prefixes.iter().any(|p| {
                    trimmed.contains(&format!("{p}{symbol}"))
                        || trimmed.contains(&format!("{p} {symbol}"))
                });
                if matched {
                    hits.push(serde_json::json!({
                        "file": path.display().to_string(),
                        "line": line_no + 1,
                        "text": trimmed,
                    }));
                    if hits.len() >= 50 {
                        break 'outer;
                    }
                }
            }
        }
    }

    Ok(serde_json::json!({ "symbol": symbol, "hits": hits, "total": hits.len() }))
}

// ---------------------------------------------------------------------------
// Tool: find_file_by_intent
// ---------------------------------------------------------------------------
// Params: { "intent": "checkout validation logic" }

fn find_file_by_intent(input: &ToolInput) -> Result<serde_json::Value> {
    let intent = input
        .params
        .get("intent")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing param: intent"))?;

    // Tokenise intent into meaningful keywords (>3 chars)
    let keywords: Vec<String> = intent
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 3)
        .map(|w| w.to_lowercase())
        .collect();

    let mut scored: Vec<(f32, String)> = Vec::new();

    for root in &input.workspace_roots {
        for entry in walkdir_files(root) {
            let path = entry.path().to_owned();
            let path_str = path.display().to_string().to_lowercase();

            let mut score: f32 = 0.0;

            // Path-level scoring (double weight)
            for kw in &keywords {
                if path_str.contains(kw.as_str()) {
                    score += 2.0;
                }
            }

            // Content-level scoring (first 4 KB only, for speed)
            if let Ok(content) = std::fs::read_to_string(&path) {
                let preview = &content[..content.len().min(4096)];
                let lower = preview.to_lowercase();
                for kw in &keywords {
                    let count = lower.matches(kw.as_str()).count() as f32;
                    score += count.min(5.0); // cap per-keyword contribution
                }
            }

            if score > 0.0 {
                scored.push((score, path.display().to_string()));
            }
        }
    }

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(20);

    let results: Vec<serde_json::Value> = scored
        .iter()
        .map(|(score, file)| serde_json::json!({ "file": file, "score": score }))
        .collect();

    Ok(serde_json::json!({ "intent": intent, "results": results }))
}

// ---------------------------------------------------------------------------
// Tool: search_workspace
// ---------------------------------------------------------------------------
// Params: { "query": "pattern", "regex": false, "max_results": 50 }

fn search_workspace(input: &ToolInput) -> Result<serde_json::Value> {
    let query = input
        .params
        .get("query")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing param: query"))?;
    let is_regex = input
        .params
        .get("regex")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let max = input
        .params
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as usize;

    let re = if is_regex {
        Some(regex::Regex::new(query).map_err(|e| anyhow!("Bad regex: {e}"))?)
    } else {
        None
    };
    let query_lower = query.to_lowercase();

    let mut results: Vec<serde_json::Value> = Vec::new();

    'outer: for root in &input.workspace_roots {
        for entry in walkdir_files(root) {
            let path = entry.path().to_owned();
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };

            for (line_no, line) in content.lines().enumerate() {
                let matched = if let Some(re) = &re {
                    re.is_match(line)
                } else {
                    line.to_lowercase().contains(&query_lower)
                };

                if matched {
                    results.push(serde_json::json!({
                        "file": path.display().to_string(),
                        "line": line_no + 1,
                        "text": line.trim(),
                    }));
                    if results.len() >= max {
                        break 'outer;
                    }
                }
            }
        }
    }

    Ok(serde_json::json!({ "query": query, "results": results, "total": results.len() }))
}

// ---------------------------------------------------------------------------
// Tool: get_related_tests
// ---------------------------------------------------------------------------
// Params: { "file": "src/checkout.ts" }

fn get_related_tests(input: &ToolInput) -> Result<serde_json::Value> {
    let target = input
        .params
        .get("file")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing param: file"))?;

    let stem = Path::new(target)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(target)
        .to_lowercase();

    let test_markers = ["test", "spec", "__tests__", "_test"];
    let mut related: Vec<String> = Vec::new();

    for root in &input.workspace_roots {
        for entry in walkdir_files(root) {
            let path = entry.path().to_owned();
            let path_str = path.display().to_string().to_lowercase();

            let is_test_location = test_markers.iter().any(|m| path_str.contains(m));
            if !is_test_location {
                continue;
            }

            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();

            if file_name.contains(&stem) {
                related.push(path.display().to_string());
            }
        }
    }

    related.truncate(20);
    Ok(serde_json::json!({ "source_file": target, "related_tests": related }))
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Walk a directory, skipping known build/dependency/binary directories.
fn walkdir_files(root: &str) -> impl Iterator<Item = walkdir::DirEntry> {
    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| !is_ignored(e.path()))
}

fn is_ignored(path: &Path) -> bool {
    const IGNORED_DIRS: &[&str] = &[
        "node_modules",
        ".git",
        "target",
        "dist",
        "build",
        ".next",
        ".nuxt",
        "__pycache__",
        ".cache",
        ".venv",
        ".mypy_cache",
        "coverage",
    ];
    const IGNORED_EXTS: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "ico", "woff", "woff2", "ttf", "otf", "eot", "pdf",
        "exe", "dll", "so", "dylib", "lock", "bin", "zip", "tar", "gz",
    ];

    let s = path.display().to_string();
    let sep = std::path::MAIN_SEPARATOR;
    if IGNORED_DIRS
        .iter()
        .any(|d| s.contains(&format!("{sep}{d}{sep}")) || s.contains(&format!("/{d}/")))
    {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| IGNORED_EXTS.contains(&ext))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn input(tool: &str, params: serde_json::Value) -> ToolInput {
        ToolInput {
            tool: tool.to_string(),
            workspace_roots: vec![],
            params,
        }
    }

    #[test]
    fn unknown_tool_returns_error() {
        let out = dispatch(&input("no_such_tool", serde_json::Value::Null));
        assert!(!out.ok);
        assert!(out.error.as_deref().unwrap_or("").contains("Unknown tool"));
    }

    #[test]
    fn find_symbol_missing_param() {
        let out = dispatch(&input("find_symbol", serde_json::json!({})));
        assert!(!out.ok);
        assert!(out.error.as_deref().unwrap_or("").contains("symbol"));
    }

    #[test]
    fn search_workspace_empty_roots_returns_empty() {
        let out = dispatch(&input(
            "search_workspace",
            serde_json::json!({ "query": "hello" }),
        ));
        assert!(out.ok);
        assert_eq!(out.data["results"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn get_related_tests_missing_param() {
        let out = dispatch(&input("get_related_tests", serde_json::json!({})));
        assert!(!out.ok);
    }

    #[test]
    fn find_file_by_intent_missing_param() {
        let out = dispatch(&input("find_file_by_intent", serde_json::json!({})));
        assert!(!out.ok);
    }

    #[test]
    fn find_file_by_intent_empty_roots() {
        let out = dispatch(&input(
            "find_file_by_intent",
            serde_json::json!({ "intent": "checkout validation" }),
        ));
        assert!(out.ok);
        assert_eq!(out.data["results"].as_array().unwrap().len(), 0);
    }
}
