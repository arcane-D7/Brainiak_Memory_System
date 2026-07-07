use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct RubyBackend;

impl LanguageBackend for RubyBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_ruby::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "ruby"
    }

    fn extensions(&self) -> &[&str] {
        &["rb", "ruby"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("method", SymbolKind::Method),
            ("singleton_method", SymbolKind::Method),
            ("class", SymbolKind::Class),
            ("module", SymbolKind::Module),
            ("call", SymbolKind::Function),
            ("assignment", SymbolKind::Variable),
            ("constant_assignment", SymbolKind::Constant),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (method name: (identifier) @name) @method
        (singleton_method name: (identifier) @name) @method
        (class name: (constant) @name) @class
        (module name: (constant) @name) @module
        "#
    }
}
