use crate::ast_node::AstNode;

/// Replace the text spanned by `node` with `replacement`, using byte offsets.
///
/// This is more precise than line-based replacement because it uses the
/// `start_byte` and `end_byte` fields of the `AstNode`.
pub fn replace_node_bytes(source: &str, node: &AstNode, replacement: &str) -> String {
    let mut result = String::with_capacity(source.len() + replacement.len());
    result.push_str(&source[..node.start_byte]);
    result.push_str(replacement);
    result.push_str(&source[node.end_byte..]);
    result
}

/// Insert `code` into a block node (e.g. a function body, class body).
///
/// The insertion happens just before the closing brace of the block, with
/// one level of indentation.
pub fn insert_into_block(source: &str, block_node: &AstNode, code: &str) -> String {
    let insert_point = block_node.end_byte.saturating_sub(1);
    let mut result = String::with_capacity(source.len() + code.len());
    result.push_str(&source[..insert_point]);
    result.push_str("    ");
    result.push_str(code);
    result.push('\n');
    result.push_str(&source[insert_point..]);
    result
}
