use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct GoBackend;

impl LanguageBackend for GoBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_go::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "go"
    }

    fn extensions(&self) -> &[&str] {
        &["go"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_declaration", SymbolKind::Function),
            ("method_declaration", SymbolKind::Method),
            ("struct_type", SymbolKind::Struct),
            ("interface_type", SymbolKind::Interface),
            ("field_declaration", SymbolKind::Field),
            ("const_declaration", SymbolKind::Constant),
            ("var_declaration", SymbolKind::Variable),
            ("import_declaration", SymbolKind::Import),
            ("type_declaration", SymbolKind::TypeAlias),
            ("type_spec", SymbolKind::TypeAlias),
            ("func_literal", SymbolKind::Function),
            ("call_expression", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_declaration name: (identifier) @name) @function
        (method_declaration name: (field_identifier) @name) @method
        (import_declaration) @import
        "#
    }
}
