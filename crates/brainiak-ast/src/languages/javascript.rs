use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct JavaScriptBackend;

impl LanguageBackend for JavaScriptBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_javascript::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "javascript"
    }

    fn extensions(&self) -> &[&str] {
        &["js", "jsx", "mjs", "cjs"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_declaration", SymbolKind::Function),
            ("method_definition", SymbolKind::Method),
            ("class_declaration", SymbolKind::Class),
            ("variable_declaration", SymbolKind::Variable),
            ("arrow_function", SymbolKind::Function),
            ("property", SymbolKind::Property),
            ("import_statement", SymbolKind::Import),
            ("export_statement", SymbolKind::Import),
            ("call_expression", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_declaration name: (identifier) @name) @function
        (method_definition name: (property_identifier) @name) @method
        (class_declaration name: (identifier) @name) @class
        "#
    }
}
