use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct CBackend;

impl LanguageBackend for CBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_c::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "c"
    }

    fn extensions(&self) -> &[&str] {
        &["c", "h"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_definition", SymbolKind::Function),
            ("struct_specifier", SymbolKind::Struct),
            ("enum_specifier", SymbolKind::Enum),
            ("union_specifier", SymbolKind::Union),
            ("declaration", SymbolKind::Variable),
            ("field_declaration", SymbolKind::Field),
            ("parameter_declaration", SymbolKind::Variable),
            ("preproc_function_def", SymbolKind::Macro),
            ("preproc_def", SymbolKind::Constant),
            ("preproc_include", SymbolKind::Import),
            ("call_expression", SymbolKind::Function),
            ("init_declarator", SymbolKind::Variable),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_definition name: (identifier) @name) @function
        (struct_specifier name: (identifier) @name) @struct
        (enum_specifier name: (identifier) @name) @enum
        (union_specifier name: (identifier) @name) @union
        "#
    }
}
