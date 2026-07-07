use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct RustBackend;

impl LanguageBackend for RustBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_rust::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "rust"
    }

    fn extensions(&self) -> &[&str] {
        &["rs"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_item", SymbolKind::Function),
            ("struct_item", SymbolKind::Struct),
            ("enum_item", SymbolKind::Enum),
            ("enum_variant", SymbolKind::EnumVariant),
            ("trait_item", SymbolKind::Trait),
            ("impl_item", SymbolKind::Impl),
            ("module_declaration", SymbolKind::Module),
            ("macro_definition", SymbolKind::Macro),
            ("const_item", SymbolKind::Constant),
            ("static_item", SymbolKind::Constant),
            ("type_item", SymbolKind::TypeAlias),
            ("field_declaration", SymbolKind::Field),
            ("call_expression", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_item name: (identifier) @name) @function
        (struct_item name: (type_identifier) @name) @struct
        (enum_item name: (type_identifier) @name) @enum
        (trait_item name: (type_identifier) @name) @trait
        (impl_item type: (type_identifier) @name) @impl
        (module_declaration name: (identifier) @name) @module
        (macro_definition name: (identifier) @name) @macro
        (const_item name: (identifier) @name) @constant
        (type_item name: (type_identifier) @name) @type_alias
        "#
    }
}
