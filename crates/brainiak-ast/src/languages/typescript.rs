use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct TypeScriptBackend;

impl LanguageBackend for TypeScriptBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    }

    fn name(&self) -> &str {
        "typescript"
    }

    fn extensions(&self) -> &[&str] {
        &["ts", "tsx"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_declaration", SymbolKind::Function),
            ("method_definition", SymbolKind::Method),
            ("class_declaration", SymbolKind::Class),
            ("interface_declaration", SymbolKind::Interface),
            ("enum_declaration", SymbolKind::Enum),
            ("type_alias_declaration", SymbolKind::TypeAlias),
            ("module_declaration", SymbolKind::Module),
            ("variable_declaration", SymbolKind::Variable),
            ("arrow_function", SymbolKind::Function),
            ("abstract_method_signature", SymbolKind::AbstractMethod),
            ("property_signature", SymbolKind::Property),
            ("method_signature", SymbolKind::Method),
            ("import_statement", SymbolKind::Import),
            ("export_statement", SymbolKind::Import),
            ("call_expression", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_declaration name: (identifier) @name) @function
        (method_definition name: (property_identifier) @name) @method
        (class_declaration name: (type_identifier) @name) @class
        (interface_declaration name: (type_identifier) @name) @interface
        (enum_declaration name: (identifier) @name) @enum
        (type_alias_declaration name: (type_identifier) @name) @type_alias
        (module_declaration name: (identifier) @name) @module
        (abstract_method_signature name: (property_identifier) @name) @abstract_method
        "#
    }
}
