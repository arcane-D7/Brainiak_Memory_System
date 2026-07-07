use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator};

use crate::ast_node::AstNode;
use crate::backend::LanguageBackend;

/// Parse a source string using the given language backend and return a tree
/// of `AstNode` values.
pub fn parse_source(source: &str, backend: &dyn LanguageBackend) -> anyhow::Result<AstNode> {
    let mut parser = Parser::new();
    parser
        .set_language(&backend.ts_language())
        .map_err(|e| anyhow::anyhow!("failed to set language: {e}"))?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| anyhow::anyhow!("Failed to parse source"))?;

    Ok(build_ast_tree(tree.root_node(), source.as_bytes(), backend))
}

/// Recursively build an `AstNode` tree from a tree-sitter `Node`.
fn build_ast_tree(node: Node, source: &[u8], backend: &dyn LanguageBackend) -> AstNode {
    let kind_str = node.kind();
    let kind_map = backend.kind_map();

    // Check if this node kind is in our kind_map
    let symbol_kind = kind_map
        .iter()
        .find(|(ts_kind, _)| *ts_kind == kind_str)
        .map(|(_, sk)| *sk);

    // If not in kind_map, this is a structural node (not a symbol) — still
    // recurse into children.
    let (kind, name) = if let Some(sk) = symbol_kind {
        let kind = format!("{:?}", sk).to_lowercase();
        let name = extract_name(&node, source).unwrap_or_default();
        (kind, name)
    } else {
        (kind_str.to_string(), String::new())
    };

    // Recursively build children
    let mut cursor = node.walk();
    let children: Vec<AstNode> = node
        .named_children(&mut cursor)
        .map(|child| build_ast_tree(child, source, backend))
        .collect();

    let start_byte = node.start_byte();
    let end_byte = node.end_byte();
    let text = std::str::from_utf8(&source[start_byte..end_byte])
        .unwrap_or("")
        .to_string();

    AstNode {
        kind,
        name,
        text,
        start_line: node.start_position().row + 1,
        end_line: node.end_position().row + 1,
        start_byte,
        end_byte,
        children,
        language: backend.name().to_string(),
    }
}

/// Try to extract the name of a symbol node.
///
/// First attempts the "name" field (tree-sitter field). Falls back to the
/// first child whose kind is `identifier` or `type_identifier`.
fn extract_name(node: &Node, source: &[u8]) -> Option<String> {
    // Try to get the "name" field
    if let Some(name_node) = node.child_by_field_name("name") {
        return name_node.utf8_text(source).ok().map(|s| s.to_string());
    }
    // Fallback: look for first identifier child
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        let kind = child.kind();
        if kind == "identifier" || kind == "type_identifier" {
            return child.utf8_text(source).ok().map(|s| s.to_string());
        }
    }
    None
}

/// Run a tree-sitter query against the given source and return capture
/// groups as a vector of `(capture_name, AstNode)` pairs.
pub fn run_query(
    source: &str,
    query_str: &str,
    backend: &dyn LanguageBackend,
) -> anyhow::Result<Vec<(String, AstNode)>> {
    let query = Query::new(&backend.ts_language(), query_str)
        .map_err(|e| anyhow::anyhow!("failed to compile query: {e}"))?;

    let mut parser = Parser::new();
    parser
        .set_language(&backend.ts_language())
        .map_err(|e| anyhow::anyhow!("failed to set language: {e}"))?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| anyhow::anyhow!("Failed to parse source"))?;

    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    let mut results = Vec::new();
    while let Some(match_) = matches.next() {
        for capture in match_.captures {
            let capture_name = query.capture_names()[capture.index as usize].to_string();
            let ast_node = build_ast_tree(capture.node, source.as_bytes(), backend);
            results.push((capture_name, ast_node));
        }
    }
    Ok(results)
}
