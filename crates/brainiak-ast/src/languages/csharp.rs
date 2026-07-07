use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct CSharpBackend;

impl LanguageBackend for CSharpBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_c_sharp::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "csharp"
    }

    fn extensions(&self) -> &[&str] {
        &["cs"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("class_declaration", SymbolKind::Class),
            ("struct_declaration", SymbolKind::Struct),
            ("interface_declaration", SymbolKind::Interface),
            ("enum_declaration", SymbolKind::Enum),
            ("method_declaration", SymbolKind::Method),
            ("constructor_declaration", SymbolKind::Constructor),
            ("destructor_declaration", SymbolKind::Destructor),
            ("property_declaration", SymbolKind::Property),
            ("field_declaration", SymbolKind::Field),
            ("event_declaration", SymbolKind::Field),
            ("variable_declaration", SymbolKind::Variable),
            ("delegate_declaration", SymbolKind::Function),
            ("namespace_declaration", SymbolKind::Namespace),
            ("record_declaration", SymbolKind::Class),
            ("using_directive", SymbolKind::Import),
            ("invocation_expression", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (class_declaration name: (identifier) @name) @class
        (struct_declaration name: (identifier) @name) @struct
        (interface_declaration name: (identifier) @name) @interface
        (enum_declaration name: (identifier) @name) @enum
        (method_declaration name: (identifier) @name) @method
        (constructor_declaration name: (identifier) @name) @constructor
        (property_declaration name: (identifier) @name) @property
        (namespace_declaration name: (identifier) @name) @namespace
        (record_declaration name: (identifier) @name) @class
        "#
    }
}
