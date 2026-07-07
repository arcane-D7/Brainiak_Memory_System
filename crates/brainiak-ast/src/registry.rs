use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

use crate::backend::LanguageBackend;

/// A registry of language backends, keyed by name and file extension.
pub struct LanguageRegistry {
    by_name: HashMap<String, Arc<dyn LanguageBackend>>,
    by_extension: HashMap<String, String>,
}

impl LanguageRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            by_name: HashMap::new(),
            by_extension: HashMap::new(),
        }
    }

    /// Register a language backend.
    ///
    /// The backend's name and all its extensions are indexed for fast lookup.
    pub fn register(&mut self, backend: Arc<dyn LanguageBackend>) {
        let name = backend.name().to_string();
        for ext in backend.extensions() {
            self.by_extension.insert(ext.to_string(), name.clone());
        }
        self.by_name.insert(name, backend);
    }

    /// Look up a backend by language name.
    pub fn get(&self, name: &str) -> Option<Arc<dyn LanguageBackend>> {
        self.by_name.get(name).cloned()
    }

    /// Look up a backend by file path (extension-based).
    pub fn from_path(&self, path: &Path) -> Option<Arc<dyn LanguageBackend>> {
        let ext = path.extension()?.to_str()?;
        let name = self.by_extension.get(ext)?;
        self.get(name)
    }

    /// List all registered language names.
    pub fn list(&self) -> Vec<&str> {
        self.by_name.keys().map(|s| s.as_str()).collect()
    }
}

impl Default for LanguageRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Global singleton
// ---------------------------------------------------------------------------

static REGISTRY: OnceLock<RwLock<LanguageRegistry>> = OnceLock::new();

/// Access the global language registry.
pub fn registry() -> &'static RwLock<LanguageRegistry> {
    REGISTRY.get_or_init(|| {
        let mut reg = LanguageRegistry::new();
        register_builtin(&mut reg);
        RwLock::new(reg)
    })
}

/// Register a new language backend into the global registry at runtime.
pub fn register_language(backend: Arc<dyn LanguageBackend>) -> anyhow::Result<()> {
    let mut reg = registry()
        .write()
        .map_err(|e| anyhow::anyhow!("registry lock: {e}"))?;
    reg.register(backend);
    Ok(())
}

// ---------------------------------------------------------------------------
// Built-in language registration
// ---------------------------------------------------------------------------

#[allow(unused_variables)]
fn register_builtin(reg: &mut LanguageRegistry) {
    #[cfg(feature = "lang-rust")]
    reg.register(Arc::new(crate::languages::rust::RustBackend));
    #[cfg(feature = "lang-typescript")]
    reg.register(Arc::new(crate::languages::typescript::TypeScriptBackend));
    #[cfg(feature = "lang-javascript")]
    reg.register(Arc::new(crate::languages::javascript::JavaScriptBackend));
    #[cfg(feature = "lang-python")]
    reg.register(Arc::new(crate::languages::python::PythonBackend));
    #[cfg(feature = "lang-csharp")]
    reg.register(Arc::new(crate::languages::csharp::CSharpBackend));
    #[cfg(feature = "lang-java")]
    reg.register(Arc::new(crate::languages::java::JavaBackend));
    #[cfg(feature = "lang-php")]
    reg.register(Arc::new(crate::languages::php::PhpBackend));
    #[cfg(feature = "lang-ruby")]
    reg.register(Arc::new(crate::languages::ruby::RubyBackend));
    #[cfg(feature = "lang-go")]
    reg.register(Arc::new(crate::languages::go::GoBackend));
    #[cfg(feature = "lang-c")]
    reg.register(Arc::new(crate::languages::c::CBackend));
    #[cfg(feature = "lang-cpp")]
    reg.register(Arc::new(crate::languages::cpp::CppBackend));
}
