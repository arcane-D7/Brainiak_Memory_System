use serde::{Deserialize, Serialize};
use tree_sitter::Language as TSLanguage;

/// Kinds of symbol that a language backend can produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Class,
    Struct,
    Enum,
    EnumVariant,
    Interface,
    Trait,
    Union,
    TypeAlias,
    Function,
    Method,
    Constructor,
    Destructor,
    AbstractMethod,
    Variable,
    Field,
    Constant,
    Property,
    Module,
    Namespace,
    Macro,
    Impl,
    Import,
    Attribute,
}

/// Trait that each language backend must implement.
///
/// Provides the tree-sitter `Language`, file extensions, a kind map for
/// converting tree-sitter node kinds into `SymbolKind` values, and
/// tree-sitter query strings for outline / signature extraction.
pub trait LanguageBackend: Send + Sync {
    /// The tree-sitter `Language` object for this language.
    fn ts_language(&self) -> TSLanguage;

    /// Display name, e.g. "rust", "typescript".
    fn name(&self) -> &str;

    /// File extensions this backend handles (without leading dot).
    fn extensions(&self) -> &[&str];

    /// Mapping from tree-sitter node kind strings to `SymbolKind`.
    fn kind_map(&self) -> &[(&str, SymbolKind)];

    /// Tree-sitter query for extracting an outline of the file.
    fn outline_query(&self) -> &str;

    /// Optional tree-sitter query for extracting function/method signatures.
    fn signature_query(&self) -> Option<&str> {
        None
    }

    /// Optional list of languages that can be injected into this language's
    /// source (e.g. SQL in Python strings, JS in HTML).
    fn injectable_languages(&self) -> Option<&[&str]> {
        None
    }
}
