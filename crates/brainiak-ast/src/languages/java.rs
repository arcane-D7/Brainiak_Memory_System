use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct JavaBackend;

impl LanguageBackend for JavaBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_java::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "java"
    }

    fn extensions(&self) -> &[&str] {
        &["java"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("class_declaration", SymbolKind::Class),
            ("interface_declaration", SymbolKind::Interface),
            ("enum_declaration", SymbolKind::Enum),
            ("record_declaration", SymbolKind::Class),
            ("method_declaration", SymbolKind::Method),
            ("constructor_declaration", SymbolKind::Constructor),
            ("field_declaration", SymbolKind::Field),
            ("variable_declaration", SymbolKind::Variable),
            ("annotation_type_declaration", SymbolKind::Interface),
            ("package_declaration", SymbolKind::Namespace),
            ("import_declaration", SymbolKind::Import),
            ("method_invocation", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (class_declaration name: (identifier) @name) @class
        (interface_declaration name: (identifier) @name) @interface
        (enum_declaration name: (identifier) @name) @enum
        (record_declaration name: (identifier) @name) @class
        (method_declaration name: (identifier) @name) @method
        (constructor_declaration name: (identifier) @name) @constructor
        "#
    }
}
