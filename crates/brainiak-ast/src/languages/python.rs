use crate::backend::{LanguageBackend, SymbolKind};
use tree_sitter::Language as TSLanguage;

pub struct PythonBackend;

impl LanguageBackend for PythonBackend {
    fn ts_language(&self) -> TSLanguage {
        tree_sitter_python::LANGUAGE.into()
    }

    fn name(&self) -> &str {
        "python"
    }

    fn extensions(&self) -> &[&str] {
        &["py"]
    }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_definition", SymbolKind::Function),
            ("class_definition", SymbolKind::Class),
            ("decorated_definition", SymbolKind::Function),
            ("assignment", SymbolKind::Variable),
            ("import_statement", SymbolKind::Import),
            ("import_from_statement", SymbolKind::Import),
            ("call", SymbolKind::Function),
            ("lambda", SymbolKind::Function),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (function_definition name: (identifier) @name) @function
        (class_definition name: (identifier) @name) @class
        (decorated_definition
          (function_definition name: (identifier) @name) @function)
        "#
    }
}
