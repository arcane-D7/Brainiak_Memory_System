use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct PhpBackend;

impl LanguageBackend for PhpBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_php::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "php"
    }

    fn extensions(&self) -> &[&str] {
        &["php"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_definition", SymbolKind::Function),
            ("method_declaration", SymbolKind::Method),
            ("class_declaration", SymbolKind::Class),
            ("interface_declaration", SymbolKind::Interface),
            ("trait_declaration", SymbolKind::Trait),
            ("enum_declaration", SymbolKind::Enum),
            ("property_declaration", SymbolKind::Property),
            ("constant_declaration", SymbolKind::Constant),
            ("variable", SymbolKind::Variable),
            ("namespace_definition", SymbolKind::Namespace),
            ("namespace_use_declaration", SymbolKind::Import),
            ("function_call_expression", SymbolKind::Function),
            ("anonymous_function", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_definition name: (identifier) @name) @function
        (method_declaration name: (identifier) @name) @method
        (class_declaration name: (identifier) @name) @class
        (interface_declaration name: (identifier) @name) @interface
        (trait_declaration name: (identifier) @name) @trait
        (enum_declaration name: (identifier) @name) @enum
        (namespace_definition name: (identifier) @name) @namespace
        "#
    }
}
