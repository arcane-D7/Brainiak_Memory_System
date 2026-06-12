//! Brainiak AST — Lightweight source-code parsing and structural outline.
//!
//! This crate provides a simplified AST abstraction over source files.
//! The current implementation uses regex-based heuristics to extract
//! structural nodes (functions, classes, impls, structs, enums, traits,
//! interfaces).  A future iteration will swap the parser backend for
//! tree-sitter without changing the public API.
//!
//! TODO: Replace regex stub with tree-sitter integration.

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Supported programming languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Rust,
    JavaScript,
    TypeScript,
    Python,
}

/// A node in the simplified AST.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstNode {
    /// Structural kind: "function", "class", "struct", "enum", "trait",
    /// "interface", "impl", "method", etc.
    pub kind: String,
    /// Source text of the node (signature or full body depending on context).
    pub text: String,
    /// 1-based start line.
    pub start_line: usize,
    /// 1-based end line (inclusive).
    pub end_line: usize,
    /// Child nodes — e.g. methods inside a class or impl.
    pub children: Vec<AstNode>,
}

/// Detect the source language from a file extension.
///
/// Returns `None` for unsupported extensions.
pub fn detect_language(path: &Path) -> Option<Language> {
    match path.extension().and_then(|e| e.to_str())? {
        "rs" => Some(Language::Rust),
        "js" => Some(Language::JavaScript),
        "jsx" => Some(Language::JavaScript),
        "ts" => Some(Language::TypeScript),
        "tsx" => Some(Language::TypeScript),
        "py" => Some(Language::Python),
        _ => None,
    }
}

/// Parse a file and return a simplified AST.
///
/// Uses regex-based heuristics.  This is intentionally lightweight and
/// avoids pulling in heavy parser dependencies; accuracy is "good enough"
/// for structural outline / skeletonization.
pub fn parse_file(path: &Path, lang: Language) -> Result<AstNode> {
    let source = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = source.lines().collect();

    let children = match lang {
        Language::Rust => parse_rust(&source, &lines),
        Language::JavaScript => parse_js_ts(&source, &lines, false),
        Language::TypeScript => parse_js_ts(&source, &lines, true),
        Language::Python => parse_python(&source, &lines),
    };

    Ok(AstNode {
        kind: "file".to_string(),
        text: path.to_string_lossy().into_owned(),
        start_line: 1,
        end_line: lines.len().max(1),
        children,
    })
}

/// Extract the structural outline from an AST node.
///
/// `max_depth` limits how many levels of children are included.  A depth
/// of `1` returns only top-level declarations; depth `2` also includes
/// direct children (e.g. methods inside impls).
pub fn outline(node: &AstNode, max_depth: usize) -> Vec<AstNode> {
    if max_depth == 0 {
        return vec![];
    }
    let mut out: Vec<AstNode> = Vec::new();
    for child in &node.children {
        let mut cloned = child.clone();
        if max_depth > 1 {
            cloned.children = outline(child, max_depth - 1);
        } else {
            cloned.children.clear();
        }
        out.push(cloned);
    }
    out
}

/// Find the AST node that spans a given 1-based line number.
pub fn find_node_at_line(node: &AstNode, line: usize) -> Option<AstNode> {
    if node.start_line <= line && line <= node.end_line {
        for child in &node.children {
            if let Some(found) = find_node_at_line(child, line) {
                return Some(found);
            }
        }
        return Some(node.clone());
    }
    None
}

/// Replace a node's text in the original source and return the new source.
///
/// The replacement is line-range based: the lines from `node.start_line`
/// to `node.end_line` (1-based, inclusive) are replaced with
/// `replacement`.
pub fn replace_node(source: &str, node: &AstNode, replacement: &str) -> Result<String> {
    let lines: Vec<&str> = source.lines().collect();
    let start = node.start_line.saturating_sub(1);
    let end = node.end_line.min(lines.len());
    if start > lines.len() {
        anyhow::bail!(
            "node start_line {} exceeds source length {}",
            node.start_line,
            lines.len()
        );
    }
    let mut result = String::new();
    for (idx, line) in lines.iter().enumerate() {
        if idx == start {
            result.push_str(replacement);
            if !replacement.ends_with('\n') {
                result.push('\n');
            }
        }
        if idx < start || idx >= end {
            result.push_str(line);
            result.push('\n');
        }
    }
    if start == lines.len() {
        result.push_str(replacement);
        if !replacement.ends_with('\n') {
            result.push('\n');
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// Rust regex parser
// ---------------------------------------------------------------------------

fn parse_rust(source: &str, lines: &[&str]) -> Vec<AstNode> {
    let mut nodes: Vec<AstNode> = Vec::new();

    // struct / enum / trait / fn / impl / const / static / type / mod / macro_rules!
    let re = Regex::new(
        r#"(?m)^(?:\s*|(?:pub\s+)?)(?:fn|struct|enum|trait|impl|const|static|type|mod|macro_rules!|use)\s+"#
    ).unwrap();

    for mat in re.find_iter(source) {
        let start_line = byte_to_line(source, mat.start()).max(1);
        let end_line = find_block_end(source, lines, start_line);
        let text = extract_lines(lines, start_line, end_line);

        let raw_kind = mat
            .as_str()
            .split_whitespace()
            .next()
            .unwrap_or("unknown")
            .to_string();
        let kind = raw_kind.trim_start_matches("pub").trim().to_string();

        nodes.push(AstNode {
            kind,
            text: text.to_string(),
            start_line,
            end_line,
            children: Vec::new(),
        });
    }
    nodes
}

// ---------------------------------------------------------------------------
// JS / TS regex parser
// ---------------------------------------------------------------------------

fn parse_js_ts(source: &str, lines: &[&str], _is_ts: bool) -> Vec<AstNode> {
    let mut nodes: Vec<AstNode> = Vec::new();

    // function / class / interface / const arrow / method shorthand / async function
    let re = Regex::new(
        r#"(?m)^(?:\s*|(?:export\s+|async\s+)*)(?:function|class|interface|const|let|var)\s+"#,
    )
    .unwrap();
    let method_re =
        Regex::new(r#"(?m)^\s+(?:async\s+)?(?:[a-zA-Z_$][a-zA-Z0-9_$]*\s*\(|constructor\s*\()"#)
            .unwrap();

    for mat in re.find_iter(source) {
        let start_line = byte_to_line(source, mat.start()).max(1);
        let end_line = find_block_end(source, lines, start_line);
        let text = extract_lines(lines, start_line, end_line);

        let raw = mat.as_str().trim();
        let kind = if raw.contains("class") {
            "class"
        } else if raw.contains("interface") {
            "interface"
        } else if raw.contains("function") || raw.contains("async") {
            "function"
        } else {
            "variable"
        }
        .to_string();

        let mut children = Vec::new();
        // Detect methods inside classes
        if kind == "class" {
            for mmat in method_re.find_iter(&text) {
                let mstart_relative = byte_to_line(&text, mmat.start()).max(1);
                let mtext_lines: Vec<&str> = text.lines().collect();
                let mend_relative = find_block_end(&text, &mtext_lines, mstart_relative);
                let mtext_extracted = extract_lines(&mtext_lines, mstart_relative, mend_relative);
                children.push(AstNode {
                    kind: "method".to_string(),
                    text: mtext_extracted.to_string(),
                    start_line: start_line + mstart_relative - 1,
                    end_line: start_line + mend_relative - 1,
                    children: Vec::new(),
                });
            }
        }

        nodes.push(AstNode {
            kind,
            text: text.to_string(),
            start_line,
            end_line,
            children,
        });
    }
    nodes
}

// ---------------------------------------------------------------------------
// Python regex parser
// ---------------------------------------------------------------------------

fn parse_python(source: &str, lines: &[&str]) -> Vec<AstNode> {
    let mut nodes: Vec<AstNode> = Vec::new();

    // class / def / async def
    let re = Regex::new(r#"(?m)^(?:\s*)(?:class|def|async\s+def)\s+"#).unwrap();

    for mat in re.find_iter(source) {
        let start_line = byte_to_line(source, mat.start()).max(1);
        let end_line = find_block_end_python(source, lines, start_line);
        let text = extract_lines(lines, start_line, end_line);

        let raw = mat.as_str().trim();
        let kind = if raw.starts_with("class") {
            "class"
        } else {
            "function"
        }
        .to_string();

        nodes.push(AstNode {
            kind,
            text: text.to_string(),
            start_line,
            end_line,
            children: Vec::new(), // TODO: detect methods inside classes
        });
    }
    nodes
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn byte_to_line(source: &str, byte_pos: usize) -> usize {
    source[..byte_pos.min(source.len())].lines().count().max(1)
}

fn extract_lines(lines: &[&str], start: usize, end: usize) -> String {
    let s = start.saturating_sub(1);
    let e = end.min(lines.len());
    lines[s..e].join("\n")
}

/// Heuristic: find the end of a brace-delimited block.
fn find_block_end(_source: &str, lines: &[&str], start_line: usize) -> usize {
    let start_idx = start_line.saturating_sub(1);
    if start_idx >= lines.len() {
        return start_line;
    }
    let mut depth = 0i32;
    for (offset, line) in lines.iter().enumerate().skip(start_idx) {
        for ch in line.chars() {
            match ch {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => depth -= 1,
                _ => {}
            }
        }
        if depth <= 0 && offset > start_idx {
            return offset + 1;
        }
    }
    lines.len()
}

/// Heuristic: find the end of an indentation-delimited Python block.
fn find_block_end_python(_source: &str, lines: &[&str], start_line: usize) -> usize {
    let start_idx = start_line.saturating_sub(1);
    if start_idx >= lines.len() {
        return start_line;
    }
    let base_indent = lines[start_idx]
        .chars()
        .take_while(|c| c.is_whitespace())
        .count();
    for (offset, line) in lines.iter().enumerate().skip(start_idx + 1) {
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.chars().take_while(|c| c.is_whitespace()).count();
        if indent <= base_indent && !line.trim().starts_with("#") {
            return offset;
        }
    }
    lines.len()
}
