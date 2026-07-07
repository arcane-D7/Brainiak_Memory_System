use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct CppBackend;

impl LanguageBackend for CppBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_cpp::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "cpp"
    }

    fn extensions(&self) -> &[&str] {
        &["cpp", "cc", "cxx", "hpp", "hh", "hxx"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_definition", SymbolKind::Function),
            ("class_specifier", SymbolKind::Class),
            ("struct_specifier", SymbolKind::Struct),
            ("enum_specifier", SymbolKind::Enum),
            ("union_specifier", SymbolKind::Union),
            ("template_method", SymbolKind::Method),
            ("field_declaration", SymbolKind::Field),
            ("declaration", SymbolKind::Variable),
            ("parameter_declaration", SymbolKind::Variable),
            ("preproc_function_def", SymbolKind::Macro),
            ("preproc_def", SymbolKind::Constant),
            ("preproc_include", SymbolKind::Import),
            ("call_expression", SymbolKind::Function),
            ("destructor_name", SymbolKind::Destructor),
            ("namespace_definition", SymbolKind::Namespace),
            ("using_declaration", SymbolKind::Import),
            ("alias_declaration", SymbolKind::TypeAlias),
            ("init_declarator", SymbolKind::Variable),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_definition name: (identifier) @name) @function
        (class_specifier name: (identifier) @name) @class
        (struct_specifier name: (identifier) @name) @struct
        (enum_specifier name: (identifier) @name) @enum
        (union_specifier name: (identifier) @name) @union
        (namespace_definition name: (identifier) @name) @namespace
        (alias_declaration name: (identifier) @name) @type_alias
        "#
    }
}
