//! Brainiak MCP — Skeletonization / outline tools.
//!
//! Provides `outline_module` — a token-efficient structural view of source
//! files using the `brainiak-ast` crate.

use crate::{get_str_param, get_u64_param};
use anyhow::Result;
use brainiak_ast::{detect_language, outline, parse_file};
use brainiak_core::{ToolRequest, ToolResponse};

/// `outline_module` — Extract structural skeleton of a source file.
///
/// Returns a list of top-level AST nodes (kinds, names, line ranges) and
/// computes token savings vs the original file.
pub fn outline_module_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    let max_depth = get_u64_param(request, "max_depth", 2) as usize;

    // Resolve path against workspace root
    let workspace_root = crate::tools::files::get_workspace_root();
    let resolved_path = match crate::tools::files::resolve_file_path(file_path, &workspace_root) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_path",
                    "message": e,
                }),
            });
        }
    };

    let lang = match detect_language(&resolved_path) {
        Some(l) => l,
        None => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "unsupported_language",
                    "message": format!("cannot detect language for {}", file_path)
                }),
            });
        }
    };

    let ast = match parse_file(&resolved_path, lang) {
        Ok(a) => a,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "parse_error",
                    "message": format!("failed to parse {}: {}", file_path, e)
                }),
            });
        }
    };

    let original_lines = ast.end_line;
    let skeleton = outline(&ast, max_depth);
    let outline_lines = skeleton
        .iter()
        .map(|n| {
            let child_count = n.children.len();
            let child_info = if child_count > 0 {
                format!(" +{} children", child_count)
            } else {
                String::new()
            };
            serde_json::json!({
                "kind": n.kind,
                "name": n.text.lines().next().unwrap_or("").to_string(),
                "start_line": n.start_line,
                "end_line": n.end_line,
                "child_count": child_count,
                "child_info": child_info,
            })
        })
        .collect::<Vec<_>>();

    let skeleton_line_count = skeleton.len();
    let token_savings_pct = if original_lines > 0 {
        ((original_lines - skeleton_line_count) as f64 / original_lines as f64 * 100.0).round()
    } else {
        0.0
    };

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "file_path": file_path,
            "language": format!("{:?}", lang),
            "max_depth": max_depth,
            "original_lines": original_lines,
            "outline_nodes": skeleton_line_count,
            "token_savings_percent": token_savings_pct,
            "outline": outline_lines,
            "summary": format!(
                "{}: {} lines → {} nodes (~{}% token savings)",
                file_path, original_lines, skeleton_line_count, token_savings_pct
            ),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;

    fn make_request(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test-workspace".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test-req-id".to_string(),
        }
    }

    #[test]
    fn test_outline_module_missing_file_path() {
        let request = make_request("outline_module", serde_json::json!({}));
        let result = outline_module_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_outline_module_nonexistent_file() {
        let request = make_request(
            "outline_module",
            serde_json::json!({
                "file_path": "_nonexistent_ux4804_test_file.rs",
            }),
        );
        let result = outline_module_tool(&request);
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(!response.ok, "expected error for nonexistent file");
        // Should produce either parse_error or unsupported_language
        let err = response.output["error"].as_str().unwrap_or("");
        assert!(
            err == "parse_error" || err == "unsupported_language" || err == "invalid_path",
            "unexpected error type: {}",
            err
        );
    }

    #[test]
    fn test_outline_module_valid_rust_file() {
        // Use the shared CWD_LOCK from files.rs to prevent race conditions
        let _guard = crate::tools::files::tests::CWD_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let original_cwd = std::env::current_dir().unwrap();
        let tmp_dir =
            std::env::temp_dir().join(format!("brainiak-outline-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let test_file = tmp_dir.join("test_outline.rs");
        let content = "fn hello() -> &'static str {\n    \"world\"\n}\n\nstruct MyStruct {\n    field: i32,\n}\n";
        std::fs::write(&test_file, content).unwrap();

        std::env::set_current_dir(&tmp_dir).unwrap();

        let request = make_request(
            "outline_module",
            serde_json::json!({
                "file_path": "test_outline.rs",
            }),
        );
        let result = outline_module_tool(&request);

        // Restore CWD and clean up
        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = std::fs::remove_dir_all(&tmp_dir);

        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok, "expected ok: true for valid Rust file");
        assert!(
            response.output["outline_nodes"].as_u64().unwrap_or(0) > 0,
            "expected at least one outline node"
        );
        // Should detect Rust language
        assert_eq!(response.output["language"], "Rust");
        // Max depth defaults to 2
        assert_eq!(response.output["max_depth"], 2);
        // Original lines should match our content
        let expected_lines = content.lines().count();
        assert!(
            response.output["original_lines"].as_u64().unwrap_or(0) >= expected_lines as u64,
            "expected at least {} original lines",
            expected_lines
        );
    }
}
