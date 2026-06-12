//! Brainiak MCP — Skeletonization / outline tools.
//!
//! Provides `outline_module` — a token-efficient structural view of source
//! files using the `brainiak-ast` crate.

use crate::{get_str_param, get_u64_param};
use anyhow::Result;
use brainiak_ast::{detect_language, outline, parse_file};
use brainiak_core::{ToolRequest, ToolResponse};
use std::path::Path;

/// `outline_module` — Extract structural skeleton of a source file.
///
/// Returns a list of top-level AST nodes (kinds, names, line ranges) and
/// computes token savings vs the original file.
pub fn outline_module_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    let max_depth = get_u64_param(request, "max_depth", 2) as usize;

    let path = Path::new(file_path);
    let lang = match detect_language(path) {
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

    let ast = match parse_file(path, lang) {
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
