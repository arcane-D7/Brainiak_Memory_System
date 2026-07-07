//! Brainiak AST — Lightweight source-code parsing and structural outline.
//!
//! This crate provides a simplified AST abstraction over source files.
//! The primary engine uses tree-sitter with a dynamic language registry,
//! supporting 11 languages via feature gates. Regex-based heuristics are
//! retained as a backward-compatibility fallback.

pub mod ast_node;
pub mod backend;
pub mod languages;
pub mod registry;
pub mod transform;
pub mod tree_sitter;

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

// Re-export key types
pub use ast_node::AstNode;
pub use backend::{LanguageBackend, SymbolKind};
pub use registry::{LanguageRegistry, register_language, registry};
pub use transform::{insert_into_block, replace_node_bytes};

/// Supported programming languages (legacy enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Rust,
    JavaScript,
    TypeScript,
    Python,
}

// ---------------------------------------------------------------------------
// New dynamic API (tree-sitter based)
// ---------------------------------------------------------------------------

/// Parse a file by detecting its language from the file extension and using
/// the registered tree-sitter backend.
pub fn parse_file(path: &Path) -> Result<AstNode> {
    let source = std::fs::read_to_string(path)?;
    let backend = registry()
        .read()
        .map_err(|e| anyhow::anyhow!("registry lock: {e}"))?
        .from_path(path)
        .ok_or_else(|| anyhow::anyhow!("No language backend for file: {}", path.display()))?;
    tree_sitter::parse_source(&source, &*backend)
}

/// Detect the language name from a file path using the registry.
pub fn detect_language(path: &Path) -> Option<String> {
    registry()
        .read()
        .ok()?
        .from_path(path)
        .map(|b| b.name().to_string())
}

/// List all registered language names.
pub fn list_languages() -> Vec<String> {
    registry()
        .read()
        .ok()
        .map(|r| r.list().iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Legacy API (backward compatible)
// ---------------------------------------------------------------------------

/// Detect the source language from a file extension (legacy).
///
/// Returns `None` for unsupported extensions.
pub fn detect_language_enum(path: &Path) -> Option<Language> {
    // Try the new registry first, then fall back to old extension matching
    if let Some(name) = detect_language(path) {
        match name.as_str() {
            "rust" => return Some(Language::Rust),
            "javascript" => return Some(Language::JavaScript),
            "typescript" => return Some(Language::TypeScript),
            "python" => return Some(Language::Python),
            _ => {}
        }
    }
    // Legacy fallback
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

/// Parse a file using the legacy API (language enum).
///
/// Delegates to the new tree-sitter engine when possible, with regex
/// fallback for backward compatibility.
pub fn parse_file_old(path: &Path, _lang: Language) -> Result<AstNode> {
    // Attempt the new tree-sitter engine first
    if let Ok(ast) = parse_file(path) {
        return Ok(ast);
    }
    // Fall back to regex-based parsing
    let source = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = source.lines().collect();

    let children = match _lang {
        Language::Rust => parse_rust(&source, &lines),
        Language::JavaScript => parse_js_ts(&source, &lines, false),
        Language::TypeScript => parse_js_ts(&source, &lines, true),
        Language::Python => parse_python(&source, &lines),
    };

    Ok(AstNode {
        kind: "file".to_string(),
        name: String::new(),
        text: path.to_string_lossy().into_owned(),
        start_line: 1,
        end_line: lines.len().max(1),
        start_byte: 0,
        end_byte: source.len(),
        children,
        language: format!("{:?}", _lang).to_lowercase(),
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
            name: String::new(),
            text: text.to_string(),
            start_line,
            end_line,
            start_byte: 0,
            end_byte: 0,
            children: Vec::new(),
            language: "rust".to_string(),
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
                    name: String::new(),
                    text: mtext_extracted.to_string(),
                    start_line: start_line + mstart_relative - 1,
                    end_line: start_line + mend_relative - 1,
                    start_byte: 0,
                    end_byte: 0,
                    children: Vec::new(),
                    language: "javascript".to_string(),
                });
            }
        }

        nodes.push(AstNode {
            kind,
            name: String::new(),
            text: text.to_string(),
            start_line,
            end_line,
            start_byte: 0,
            end_byte: 0,
            children,
            language: if _is_ts { "typescript" } else { "javascript" }.to_string(),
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
            name: String::new(),
            text: text.to_string(),
            start_line,
            end_line,
            start_byte: 0,
            end_byte: 0,
            children: Vec::new(), // TODO: detect methods inside classes
            language: "python".to_string(),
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
