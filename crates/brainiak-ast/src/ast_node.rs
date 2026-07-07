use serde::{Deserialize, Serialize};

/// A node in the simplified AST.
///
/// This is the universal representation produced by the tree-sitter engine.
/// Every named symbol from the source file becomes an `AstNode` with its
/// kind, name, full text, position (line and byte offsets), and children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstNode {
    /// Structural kind — "function", "class", "struct", "enum", etc.
    /// For structural/parent nodes (file, block) this is the raw tree-sitter
    /// node kind; for mapped symbols it is the `SymbolKind` name lowercased.
    pub kind: String,

    /// Extracted name of the symbol (e.g. function name, struct name).
    pub name: String,

    /// Full source text spanned by this node.
    pub text: String,

    /// 1-based start line.
    pub start_line: usize,

    /// 1-based end line (inclusive).
    pub end_line: usize,

    /// Byte offset of the start of this node in the source file.
    pub start_byte: usize,

    /// Byte offset of the end of this node in the source file.
    pub end_byte: usize,

    /// Child nodes (e.g. methods inside a class, nested functions).
    pub children: Vec<AstNode>,

    /// Language identifier (e.g. "rust", "typescript").
    pub language: String,
}
