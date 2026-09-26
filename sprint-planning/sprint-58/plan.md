# Sprint 58: MCP Tools Critical Fixes — AST, Context & Terminal

> **Date:** 2026-07-06
> **Sprint:** 58
> **Theme:** Resolver todas as 7 tools com status FAIL do MCP Tools Test Plan, usando as melhores práticas e tecnologias mais atuais
> **Duration:** 3 weeks
> **Dependencies:** Sprint 57 (Dashboard UX Polish)
> **Status:** ✅ Complete — commit `7af7de5`
> **Audit Reference:** `audits/deprecated/mcp-tools-test-plan.md` (Apêndice C — Issues Críticos)

---

## 1. Executive Summary

O MCP Tools Test Plan (`audits/deprecated/mcp-tools-test-plan.md`) testou todas as 34 tools do Brainiak MCP Server. O resultado foi **27 PASS e 7 FAIL**. Os 7 FAIL são divididos em 3 categorias:

1. **Parser AST baseado em regex** (2 tools afetadas: `insert_class_method`, indiretamente `outline_module` e `replace_ast_node`) — O parser regex não detecta `impl` blocks corretamente, não gera hierarquia de nós aninhados, e usa keywords como `kind` em vez de nomes semânticos.
2. **Falta de fallback quando não há LLM provider interno** (1 tool: `prepare_context_pack`) — A tool retorna `ok: false` silenciosamente em vez de delegar para o agente chamador.
3. **Binário `brainiak-terminal` não instalado** (4 tools: `terminal_run`, `terminal_output`, `terminal_list`, `terminal_stop`) — As tools falham com `program not found`.

Este sprint resolve todos os 7 FAIL usando as tecnologias mais atuais pesquisadas:

- **tree-sitter 0.26** com **arquitetura de registry dinâmico** para substituir o parser regex — suporte a 11 linguagens (Rust, TypeScript, JavaScript, Python, C#, Java, PHP, Ruby, Go, C, C++) via feature gates, com carregamento dinâmico de grammars em runtime via `libloading` para linguagens customizadas
- **`LanguageBackend` trait + `LanguageRegistry`** — arquitetura extensível onde adicionar uma nova linguagem não requer modificar código core, apenas implementar o trait e registrar
- **`SymbolKind` unificado** (baseado em SCIP da Sourcegraph) — taxonomia de 25+ kinds que normaliza construtos equivalentes entre linguagens (ex: Rust `trait` = Java `interface` = C# `interface`)
- **MCP `sampling/createMessage` + delegation hints** para fallback do `prepare_context_pack` — padrão canônico do MCP spec 2025-06-18
- **Instalação e mensagens de erro amigáveis** para as tools de terminal

**Pesquisa científica base:**

- tree-sitter: Brunsfeld (2018) — incremental parsing com error recovery
- Aider repo map: tree-sitter + graph ranking para context packs
- MCP spec 2025-06-18: `sampling/createMessage`, `structuredContent`, `outputSchema`
- Qdrant/Pinecone: Reciprocal Rank Fusion (RRF) para hybrid search
- rust-analyzer: rowan lossless syntax trees (referência arquitetural)

---

## 2. Goals & Objectives

| #   | Goal                                                      | KPI                                                                        | Audit Gap Addressed    |
| --- | --------------------------------------------------------- | -------------------------------------------------------------------------- | ---------------------- |
| 1   | Migrar parser AST para tree-sitter com registry dinâmico  | `insert_class_method` PASS, `impl` blocks detectados                       | Tool #14 FAIL          |
| 2   | Implementar fallback de context pack via MCP delegation   | `prepare_context_pack` retorna resultados parciais + instruções            | Tool #2 FAIL           |
| 3   | Instalar e integrar `brainiak-terminal`                   | 4 tools de terminal PASS                                                   | Tools #21-24 FAIL      |
| 4   | Corrigir serialização do `find_file_by_intent`            | Campos `path` e `score` preenchidos                                        | Tool #5 FAIL           |
| 5   | Arquitetura de registry dinâmico para todas as linguagens | Rust, TS, JS, Python, C#, Java, PHP, Ruby, Go, C, C++ parsing funcional    | Melhoria arquitetural  |
| 6   | Normalizar `kind` para `SymbolKind` unificado             | `function`, `class`, `method` em vez de `fn`, `struct`                     | Tools #12, #13         |
| 7   | Permitir registro de linguagens customizadas em runtime   | `register_language()` API pública + carregamento dinâmico via `libloading` | Extensibilidade futura |

---

## 3. Tickets

---

### MCP-5801: Migrar parser AST para tree-sitter com arquitetura de linguagem dinâmica

**Priority:** P0
**Type:** Refactor (breaking change interno) + Architecture
**Effort:** XL (12h)
**Files:**

- `crates/brainiak-ast/Cargo.toml` — adicionar deps tree-sitter + grammars feature-gated
- `crates/brainiak-ast/src/lib.rs` — rewrite completo, re-exports da nova arquitetura
- `crates/brainiak-ast/src/registry.rs` — **NOVO** — `LanguageRegistry`, registro dinâmico
- `crates/brainiak-ast/src/backend.rs` — **NOVO** — trait `LanguageBackend` + `SymbolKind`
- `crates/brainiak-ast/src/languages/` — **NOVO** — diretório com um backend por linguagem
- `crates/brainiak-ast/src/languages/mod.rs` — **NOVO** — module declarations
- `crates/brainiak-ast/src/languages/rust.rs` — **NOVO** — `RustBackend`
- `crates/brainiak-ast/src/languages/typescript.rs` — **NOVO** — `TypeScriptBackend`
- `crates/brainiak-ast/src/languages/javascript.rs` — **NOVO** — `JavaScriptBackend`
- `crates/brainiak-ast/src/languages/python.rs` — **NOVO** — `PythonBackend`
- `crates/brainiak-ast/src/languages/csharp.rs` — **NOVO** — `CSharpBackend`
- `crates/brainiak-ast/src/languages/java.rs` — **NOVO** — `JavaBackend`
- `crates/brainiak-ast/src/languages/php.rs` — **NOVO** — `PhpBackend`
- `crates/brainiak-ast/src/languages/ruby.rs` — **NOVO** — `RubyBackend`
- `crates/brainiak-ast/src/languages/go.rs` — **NOVO** — `GoBackend`
- `crates/brainiak-ast/src/languages/c.rs` — **NOVO** — `CBackend`
- `crates/brainiak-ast/src/languages/cpp.rs` — **NOVO** — `CppBackend`
- `crates/brainiak-ast/src/tree_sitter.rs` — **NOVO** — engine tree-sitter, tree walking, query API
- `crates/brainiak-ast/src/ast_node.rs` — **NOVO** — `AstNode` enhanced com `name`, `start_byte`, `end_byte`
- `crates/brainiak-ast/src/transform.rs` — **NOVO** — substituição/inserção via byte offsets
- `crates/brainiak-ast/src/dynamic.rs` — **NOVO** — carregamento dinâmico de grammars via `libloading`
- `crates/brainiak-indexer/src/lib.rs` — atualizar `detect_language()` para usar registry

**Problem:**
O parser atual usa regex (`parse_rust()` em `lib.rs:157`) com bugs conhecidos:

- `impl` blocks não detectados corretamente — `find_block_end()` calcula linhas finais erradas
- Nós aninhados não aparecem como filhos (children sempre `Vec::new()`)
- `name` contém a primeira linha do nó em vez do nome do símbolo
- `kind` usa keywords do Rust (`fn`, `struct`) em vez de nomes semânticos (`function`, `class`)
- Sem suporte multi-linguagem (apenas Rust, JS/TS, Python via regex separado)
- **Arquitetura rígida** — adicionar uma nova linguagem requer modificar o enum `Language` e adicionar uma função `parse_xxx()` — não é extensível

**Solution:**

#### Pesquisa base

- **tree-sitter 0.26** (Brunsfeld, 2018): parser incremental com error recovery, 100+ grammars disponíveis
- **ast-grep**: arquitetura de referência — `Language` trait + `SupportLang` enum (static) + `DynamicLang` (dynamic `.so` loading via `libloading`). 20+ linguagens em produção.
- **SCIP (Sourcegraph Code Intelligence Protocol)**: schema de normalização com 70+ `Symbol.Kind` values — referência para kind taxonomy unificada
- **rust-analyzer**: usa `rowan` (lossless syntax trees) — referência arquitetural, mas tree-sitter é mais pragmático para multi-linguagem
- **Aider**: usa tree-sitter para extrair repo maps com signatures de funções
- **tree-sitter-loader**: crate oficial para descoberta e carregamento de grammars em runtime
- Performance: ~6ms para arquivo de 2157 linhas, <1ms para re-parse incremental

#### Grammars disponíveis (Julho 2026)

| Linguagem  | Crate                    | Versão | Maturidade                |
| ---------- | ------------------------ | ------ | ------------------------- |
| Rust       | `tree-sitter-rust`       | 0.23.x | Production                |
| TypeScript | `tree-sitter-typescript` | 0.23.x | Production                |
| JavaScript | `tree-sitter-javascript` | 0.25   | Production                |
| Python     | `tree-sitter-python`     | 0.23.x | Production                |
| **C#**     | `tree-sitter-c-sharp`    | 0.23.5 | Comprehensive (C# 1–13.0) |
| **Java**   | `tree-sitter-java`       | 0.23.5 | Production                |
| **PHP**    | `tree-sitter-php`        | 0.24.2 | Production                |
| **Ruby**   | `tree-sitter-ruby`       | 0.23.1 | Production                |
| **Go**     | `tree-sitter-go`         | 0.25.0 | Production                |
| **C**      | `tree-sitter-c`          | 0.24.2 | Production                |
| **C++**    | `tree-sitter-cpp`        | 0.23.4 | Production                |

#### Arquitetura: Registry Dinâmico de Linguagens

```mermaid
graph TB
    subgraph "brainiak-ast"
        REG[LanguageRegistry]
        REG -->|by_name| BE1[RustBackend]
        REG -->|by_name| BE2[TypeScriptBackend]
        REG -->|by_name| BE3[CSharpBackend]
        REG -->|by_name| BE4[JavaBackend]
        REG -->|by_name| BEN[...N Backend]
        REG -->|by_extension| DET[detect_from_path]
    end

    subgraph "Per Backend (trait LanguageBackend)"
        TSLANG[ts_language] --> PARSER[Parser]
        KINDMAP[kind_map] --> NORM[Normalize AST]
        OUTLINEQ[outline_query] --> QUERY[QueryCursor]
        SIGQ[signature_query] --> SIGS[Extract Signatures]
    end

    DET -->|path.rs| BE1
    DET -->|path.cs| BE3
    DET -->|path.java| BE4
    BE1 --> PARSER
    PARSER --> TREE[Tree]
    TREE --> QUERY
    QUERY --> CAPTURES[Captures]
    CAPTURES --> NORM
    NORM --> AST[AstNode]
```

#### 1. `SymbolKind` — Taxonomia unificada (baseada em SCIP)

```rust
/// Language-agnostic symbol kinds.
/// Based on SCIP (Sourcegraph Code Intelligence Protocol) Symbol.Kind enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    // Type definitions
    Class, Struct, Enum, EnumVariant, Interface, Trait, Union, TypeAlias,
    // Functions / methods
    Function, Method, Constructor, Destructor, AbstractMethod,
    // Variables / fields
    Variable, Field, Constant, Property,
    // Modules / namespaces
    Module, Namespace,
    // Other
    Macro, Impl, Import, Attribute,
}
```

#### 2. `LanguageBackend` trait — Extensível e dinâmico

```rust
/// A language backend provides tree-sitter grammar + metadata.
/// Implementations can be static (feature-gated) or dynamic (libloading).
/// Third-party crates can implement this trait to register new languages.
pub trait LanguageBackend: Send + Sync {
    /// The tree-sitter language for parsing.
    fn ts_language(&self) -> tree_sitter::Language;

    /// Human-readable name: "rust", "csharp", "java", etc.
    fn name(&self) -> &str;

    /// File extensions: ["rs"], ["cs"], ["java", "jav"]
    fn extensions(&self) -> &[&str];

    /// Map tree-sitter node kinds to normalized SymbolKind.
    fn kind_map(&self) -> &[(&str, SymbolKind)];

    /// Pre-compiled tree-sitter query for outline/symbol extraction.
    /// S-expression that captures function/class/method definitions.
    fn outline_query(&self) -> &str;

    /// Query for extracting full function signatures (Aider pattern).
    /// Returns parameter lists, return types, etc.
    fn signature_query(&self) -> Option<&str> { None }

    /// Languages injected into this language (e.g. JS in HTML).
    fn injectable_languages(&self) -> Option<&[&str]> { None }
}
```

#### 3. `LanguageRegistry` — Registro dinâmico

```rust
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

pub struct LanguageRegistry {
    /// Name → backend (e.g. "rust" → Arc<RustBackend>)
    by_name: HashMap<String, Arc<dyn LanguageBackend>>,
    /// Extension → language name (e.g. "rs" → "rust")
    by_extension: HashMap<String, String>,
}

impl LanguageRegistry {
    /// Register a language backend at runtime.
    pub fn register(&mut self, backend: Arc<dyn LanguageBackend>) {
        let name = backend.name().to_string();
        for ext in backend.extensions() {
            self.by_extension.insert(ext.to_string(), name.clone());
        }
        self.by_name.insert(name, backend);
    }

    /// Look up by language name.
    pub fn get(&self, name: &str) -> Option<Arc<dyn LanguageBackend>> {
        self.by_name.get(name).cloned()
    }

    /// Detect language from file path — automatic, dynamic.
    pub fn from_path(&self, path: &Path) -> Option<Arc<dyn LanguageBackend>> {
        let ext = path.extension()?.to_str()?;
        let name = self.by_extension.get(ext)?;
        self.get(name)
    }

    /// List all registered languages.
    pub fn list(&self) -> Vec<&str> {
        self.by_name.keys().map(|s| s.as_str()).collect()
    }
}

/// Global registry — initialized once at startup with all feature-gated backends.
static REGISTRY: OnceLock<RwLock<LanguageRegistry>> = OnceLock::new();

pub fn registry() -> &'static RwLock<LanguageRegistry> {
    REGISTRY.get_or_init(|| {
        let mut reg = LanguageRegistry::new();
        // Register all feature-gated backends
        register_builtin(&mut reg);
        RwLock::new(reg)
    })
}

/// Register a custom language backend at runtime.
/// Third-party crates call this to add new language support.
pub fn register_language(backend: Arc<dyn LanguageBackend>) -> anyhow::Result<()> {
    let reg = registry().write().map_err(|e| anyhow::anyhow!("registry lock: {e}"))?;
    reg.register(backend);
    Ok(())
}
```

#### 4. Feature-gated backends (Cargo.toml)

```toml
[dependencies]
tree-sitter = "0.26"
serde = { workspace = true, features = ["derive"] }
serde_json.workspace = true
anyhow.workspace = true
libloading = "0.8"  # for dynamic grammar loading

# Each grammar is an optional, feature-gated dependency
[dependencies.tree-sitter-rust]
version = "0.23"
optional = true

[dependencies.tree-sitter-typescript]
version = "0.23"
optional = true

[dependencies.tree-sitter-c-sharp]
version = "0.23"
optional = true

[dependencies.tree-sitter-java]
version = "0.23"
optional = true

[dependencies.tree-sitter-php]
version = "0.24"
optional = true

[dependencies.tree-sitter-ruby]
version = "0.23"
optional = true

[dependencies.tree-sitter-go]
version = "0.25"
optional = true

[dependencies.tree-sitter-c]
version = "0.24"
optional = true

[dependencies.tree-sitter-cpp]
version = "0.23"
optional = true

[features]
# Individual language features
lang-rust = ["dep:tree-sitter-rust"]
lang-typescript = ["dep:tree-sitter-typescript"]
lang-javascript = ["dep:tree-sitter-javascript"]
lang-python = ["dep:tree-sitter-python"]
lang-csharp = ["dep:tree-sitter-c-sharp"]
lang-java = ["dep:tree-sitter-java"]
lang-php = ["dep:tree-sitter-php"]
lang-ruby = ["dep:tree-sitter-ruby"]
lang-go = ["dep:tree-sitter-go"]
lang-c = ["dep:tree-sitter-c"]
lang-cpp = ["dep:tree-sitter-cpp"]

# Convenience feature groups
lang-web = ["lang-typescript", "lang-javascript"]
lang-jvm = ["lang-java", "lang-csharp"]
lang-systems = ["lang-c", "lang-cpp", "lang-go"]
all-languages = [
    "lang-rust", "lang-typescript", "lang-javascript", "lang-python",
    "lang-csharp", "lang-java", "lang-php", "lang-ruby",
    "lang-go", "lang-c", "lang-cpp",
]
```

#### 5. Exemplo: `RustBackend`

```rust
pub struct RustBackend;

impl LanguageBackend for RustBackend {
    fn ts_language(&self) -> tree_sitter::Language {
        tree_sitter_rust::LANGUAGE.into()
    }

    fn name(&self) -> &str { "rust" }
    fn extensions(&self) -> &[&str] { &["rs"] }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("function_item",       SymbolKind::Function),
            ("struct_item",         SymbolKind::Struct),
            ("enum_item",           SymbolKind::Enum),
            ("enum_variant",        SymbolKind::EnumVariant),
            ("trait_item",          SymbolKind::Trait),
            ("impl_item",           SymbolKind::Impl),
            ("module_declaration",  SymbolKind::Module),
            ("macro_definition",    SymbolKind::Macro),
            ("const_item",          SymbolKind::Constant),
            ("static_item",        SymbolKind::Constant),
            ("type_item",           SymbolKind::TypeAlias),
            ("field_declaration",   SymbolKind::Field),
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
        "#
    }

    fn signature_query(&self) -> Option<&str> {
        Some(r#"
        (function_item
          name: (identifier) @function.name
          parameters: (parameters) @function.params
          return_type: (type_identifier)? @function.return_type
        ) @function.signature
        "#)
    }
}
```

#### 6. Exemplo: `CSharpBackend`

```rust
pub struct CSharpBackend;

impl LanguageBackend for CSharpBackend {
    fn ts_language(&self) -> tree_sitter::Language {
        tree_sitter_c_sharp::LANGUAGE.into()
    }

    fn name(&self) -> &str { "csharp" }
    fn extensions(&self) -> &[&str] { &["cs", "csx"] }

    fn kind_map(&self) -> &[(&str, SymbolKind)] {
        &[
            ("method_declaration",       SymbolKind::Method),
            ("class_declaration",        SymbolKind::Class),
            ("struct_declaration",       SymbolKind::Struct),
            ("interface_declaration",    SymbolKind::Interface),
            ("enum_declaration",         SymbolKind::Enum),
            ("enum_member_declaration",  SymbolKind::EnumVariant),
            ("namespace_declaration",    SymbolKind::Namespace),
            ("property_declaration",     SymbolKind::Property),
            ("constructor_declaration",  SymbolKind::Constructor),
            ("destructor_declaration",   SymbolKind::Destructor),
            ("field_declaration",        SymbolKind::Field),
            ("event_declaration",       SymbolKind::Field),
            ("attribute",               SymbolKind::Attribute),
        ]
    }

    fn outline_query(&self) -> &str {
        r#"
        (class_declaration name: (identifier) @name) @class
        (interface_declaration name: (identifier) @name) @interface
        (struct_declaration name: (identifier) @name) @struct
        (enum_declaration name: (identifier) @name) @enum
        (namespace_declaration name: (identifier) @name) @namespace
        (method_declaration name: (identifier) @name) @method
        (property_declaration name: (identifier) @name) @property
        "#
    }
}
```

#### 7. Mapeamento de construtos equivalentes entre linguagens

| Conceito       | Rust        | Java         | C#          | TypeScript    | Ruby         | PHP           | Go          |
| -------------- | ----------- | ------------ | ----------- | ------------- | ------------ | ------------- | ----------- |
| Interface-like | `trait`     | `interface`  | `interface` | `interface`   | `module`     | `interface`   | `interface` |
| Implementação  | `impl`      | `implements` | `:`         | `implements`  | `include`    | `implements`  | implicit    |
| Construtor     | `fn new()`  | `<Class>()`  | `<Class>()` | `constructor` | `initialize` | `__construct` | —           |
| Propriedade    | `fn` getter | `getX()`     | `property`  | `get`/`set`   | `attr_*`     | `__get`       | field       |
| Namespace      | `mod`       | `package`    | `namespace` | `module`      | `module`     | `namespace`   | `package`   |

A normalização acontece via `kind_map` — cada backend mapeia seus node kinds do tree-sitter para o mesmo `SymbolKind` unificado.

#### 8. `AstNode` enhanced

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstNode {
    pub kind: String,          // SymbolKind as string: "function", "struct", "impl", etc.
    pub name: String,          // Symbol name (ex: "parse_file") — extracted via tree-sitter field
    pub text: String,          // Source text of the node
    pub start_line: usize,     // 1-based
    pub end_line: usize,       // 1-based, inclusive
    pub start_byte: usize,     // 0-based byte offset — for precise transforms
    pub end_byte: usize,       // 0-based byte offset
    pub children: Vec<AstNode>, // Real hierarchy (methods inside impl, etc.)
    pub language: String,      // Language name: "rust", "csharp", etc.
}
```

#### 9. Carregamento dinâmico de grammars (libloading)

Para linguagens não compiladas estaticamente, carregar `.so`/`.dylib`/`.dll` em runtime:

```rust
use libloading::{Library, Symbol};
use tree_sitter::{Language as TSLanguage, LANGUAGE_VERSION, MIN_COMPATIBLE_LANGUAGE_VERSION};

pub struct DynamicBackend {
    name: String,
    extensions: Vec<String>,
    language: TSLanguage,
    kind_map: Vec<(String, SymbolKind)>,
    outline_query: String,
    _lib: Library,  // MUST hold to prevent cleanup
}

impl DynamicBackend {
    /// Load a tree-sitter grammar from a shared library at runtime.
    pub fn load(
        lib_path: &Path,
        name: &str,
        extensions: Vec<String>,
        kind_map: Vec<(String, SymbolKind)>,
        outline_query: String,
    ) -> anyhow::Result<Self> {
        let lib = unsafe { Library::new(lib_path) }
            .map_err(|e| anyhow::anyhow!("Failed to load grammar library: {e}"))?;

        let symbol_name = format!("tree_sitter_{}", name.replace('-', "_"));
        let lang_ptr = unsafe {
            let symbol: Symbol<unsafe extern "C" fn() -> *const ()> =
                lib.get(symbol_name.as_bytes())
                    .map_err(|e| anyhow::anyhow!("Symbol '{symbol_name}' not found: {e}"))?;
            symbol()
        };

        let language = unsafe { TSLanguage::from_raw(lang_ptr) };

        // ABI version check
        let version = language.version();
        if version < MIN_COMPATIBLE_LANGUAGE_VERSION || version > LANGUAGE_VERSION {
            anyhow::bail!(
                "Grammar ABI version {version} incompatible (supported: {MIN_COMPATIBLE_LANGUAGE_VERSION}-{LANGUAGE_VERSION})"
            );
        }

        Ok(Self {
            name: name.to_string(),
            extensions,
            language,
            kind_map,
            outline_query,
            _lib: lib,
        })
    }
}

impl LanguageBackend for DynamicBackend {
    fn ts_language(&self) -> TSLanguage { self.language }
    fn name(&self) -> &str { &self.name }
    fn extensions(&self) -> &[&str] { /* ... */ }
    fn kind_map(&self) -> &[(&str, SymbolKind)] { /* ... */ }
    fn outline_query(&self) -> &str { &self.outline_query }
}
```

#### 10. API pública unificada

```rust
// lib.rs — simplified public API

/// Parse a file and return a unified AST.
/// Language is auto-detected from the file extension via the registry.
pub fn parse_file(path: &Path) -> Result<AstNode> {
    let source = std::fs::read_to_string(path)?;
    let backend = registry().read()
        .map_err(|e| anyhow::anyhow!("registry lock: {e}"))?
        .from_path(path)
        .ok_or_else(|| anyhow::anyhow!("No language backend for file: {}", path.display()))?;
    parse_source(&source, &backend, path)
}

/// Parse source code with a specific language backend.
pub fn parse_source(source: &str, backend: &dyn LanguageBackend, path: &Path) -> Result<AstNode> {
    let mut parser = Parser::new();
    parser.set_language(&backend.ts_language())?;
    let tree = parser.parse(source, None)
        .ok_or_else(|| anyhow::anyhow!("Failed to parse"))?;
    build_ast_tree(tree.root_node(), source.as_bytes(), backend)
}

/// Detect language from file path — uses registry, fully dynamic.
pub fn detect_language(path: &Path) -> Option<String> {
    registry().read().ok()?
        .from_path(path)
        .map(|b| b.name().to_string())
}

/// List all registered languages.
pub fn list_languages() -> Vec<String> {
    registry().read().ok()
        .map(|r| r.list().iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

/// Register a custom language backend at runtime.
pub fn register_language(backend: Arc<dyn LanguageBackend>) -> Result<()> {
    crate::registry::register_language(backend)
}
```

#### 11. Atualização do indexer

O `brainiak-indexer` passa a usar o registry dinâmico:

```rust
// Antes (hardcoded):
pub fn detect_language(path: &str) -> String {
    match path.rsplit('.').next().unwrap_or("") {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        // ... hardcoded
    }
}

// Depois (dinâmico):
pub fn detect_language(path: &str) -> String {
    brainiak_ast::detect_language(std::path::Path::new(path))
        .unwrap_or_else(|| "plaintext".to_string())
}
```

#### 12. Transformação via byte offsets (language-agnostic)

```rust
/// Replace a node's source text using byte offsets (precise, any language).
pub fn replace_node_bytes(source: &str, node: &AstNode, replacement: &str) -> String {
    let mut result = String::with_capacity(source.len() + replacement.len());
    result.push_str(&source[..node.start_byte]);
    result.push_str(replacement);
    result.push_str(&source[node.end_byte..]);
    result
}

/// Insert a method into an impl/class block (before closing brace).
/// Works for Rust impl, Java class, C# class, Ruby class, etc.
pub fn insert_into_block(source: &str, block_node: &AstNode, code: &str) -> String {
    let insert_point = block_node.end_byte.saturating_sub(1); // before '}'
    let mut result = String::with_capacity(source.len() + code.len());
    result.push_str(&source[..insert_point]);
    result.push_str("    ");
    result.push_str(code);
    result.push('\n');
    result.push_str(&source[insert_point..]);
    result
}
```

#### Otimizações

- Cache de `Parser` por linguagem via `thread_local!`
- Pre-compile `Query` objects uma vez por backend (LazyLock)
- Reuse `TreeCursor` durante tree walking
- Incremental parsing para arquivos grandes (`Tree::edit()` + re-parse)
- ABI version checking para grammars dinâmicas

**Acceptance:**

- [ ] `cargo test -p brainiak-ast` passa com testes para `impl` blocks em Rust
- [ ] `insert_class_method` encontra `impl` blocks corretamente
- [ ] `outline_module` retorna hierarquia de nós aninhados
- [ ] `replace_ast_node` aceita tanto `function` quanto `fn` como `node_kind`
- [ ] Parsing de TypeScript, JavaScript e Python funcional
- [ ] Parsing de C#, Java, PHP, Ruby, Go, C, C++ funcional (com feature `all-languages`)
- [ ] `detect_language()` detecta todas as extensões registradas dinamicamente
- [ ] `list_languages()` retorna todas as linguagens registradas
- [ ] `register_language()` permite registrar backend customizado em runtime
- [ ] Performance: <10ms para arquivos até 5000 linhas
- [ ] `cargo check --workspace` passa
- [ ] `cargo clippy --workspace -- -D warnings` passa
- [ ] `cargo test --workspace` passa

---

### MCP-5802: Implementar fallback de context pack via MCP delegation

**Priority:** P0
**Type:** Feature
**Effort:** M (5h)
**Files:**

- `crates/brainiak-mcp/src/tools/context.rs` — modificar `prepare_context_pack`
- `crates/brainiak-retrieval/src/lib.rs` — adicionar RRF fusion quando embeddings disponíveis
- `crates/brainiak-mcp/src/schema.rs` — adicionar `DelegationHint` ao `ContextPack`

**Problem:**
`prepare_context_pack` retorna `ok: false`, `snippets: 0` quando não há model provider configurado. A tool falha silenciosamente em vez de aproveitar o BM25 (que já funciona) e delegar o reranking semântico para o agente chamador.

**Solution:**

#### Pesquisa base

- **MCP spec 2025-06-18**: `sampling/createMessage` — servidor pede ao cliente (VS Code Copilot) para executar LLM
- **MCP `structuredContent` + `outputSchema`**: resposta estruturada machine-parseable para delegação
- **Aider**: tree-sitter signatures + graph ranking (PageRank-like) para context packs
- **Qdrant/Pinecone**: Reciprocal Rank Fusion (RRF, k=60) — linear combination NÃO funciona para hybrid search
- **Cursor**: selective retrieval mesmo com 200k-1M token context windows
- **Infini-attention** (Google, 2024): compressive memory para context longo

#### 1. DelegationHint struct

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelegationHint {
    pub status: DelegationStatus,
    pub reason: Option<String>,
    pub instructions_for_agent: Option<String>,
    pub suggested_next_actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegationStatus {
    Complete,           // Resultados completos, sem ação necessária
    Partial,            // Resultados parciais, agente pode melhorar
    NeedsAgentReranking, // BM25-only, agente deve rerankear com seu LLM
}
```

#### 2. Fallback chain quando não há embeddings

```
1. BM25 over (path + symbols + doc comments)     ← sempre disponível
2. Symbol name matching (AST/index)              ← sempre disponível
3. Import graph proximity (1-hop expansion)       ← sempre disponível
4. Git recency bonus                              ← quando git disponível
5. Confidence-based delegation hint               ← sempre
6. Embedding re-ranking                           ← quando provider disponível
```

#### 3. Confidence-based delegation

```rust
match confidence {
    c if c > 0.7 => DelegationStatus::Complete,
    c if c > 0.3 => DelegationStatus::Partial,
    _ => DelegationStatus::NeedsAgentReranking,
}
```

Quando `NeedsAgentReranking`:

```json
{
  "ok": true,
  "snippets": [...],  // BM25 results (still useful!)
  "delegation": {
    "status": "needs_agent_reranking",
    "reason": "no_embedding_provider_configured",
    "instructions_for_agent": "BM25-only ranking applied. Consider reranking these candidates with your LLM or calling find_symbol for targeted lookup.",
    "suggested_next_actions": ["find_symbol", "search_workspace_memory"]
  }
}
```

#### 4. RRF Fusion quando embeddings disponíveis

Substituir o scoring aditivo atual (`bm25 + symbol + git`) por **Reciprocal Rank Fusion**:

$$\text{RRF}(d) = \sum_{r \in R} \frac{1}{k + r(d)}, \quad k = 60$$

- Rodar BM25 ranking → lista ranqueada
- Rodar embedding similarity → lista ranqueada
- Fundir com RRF (k=60, empiricamente ótimo segundo Cormack et al. 2009)

#### 5. Import graph expansion

Quando BM25 encontra seed files, expandir 1-hop no import graph para incluir módulos diretamente importados. `IndexOutput.import_graph` já tem este dado.

#### 6. Tree-sitter signatures (Aider pattern)

Incluir full function signatures (parâmetros, return types) no `symbols` field do context pack, extraídos via tree-sitter. Dá ao LLM contexto suficiente sobre APIs sem ler arquivos completos.

**Acceptance:**

- [ ] `prepare_context_pack` retorna `ok: true` com snippets BM25 mesmo sem embeddings
- [ ] `delegation` field presente na resposta com status apropriado
- [ ] Quando embeddings disponíveis, usa RRF fusion
- [ ] Import graph 1-hop expansion implementado
- [ ] `instructions_for_agent` contém mensagem útil para o agente VS Code Copilot
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

### MCP-5803: Instalar e integrar brainiak-terminal

**Priority:** P0
**Type:** Fix + Feature
**Effort:** M (4h)
**Files:**

- `scripts/install-terminal.ps1` — verificar/atualizar script de instalação
- `crates/brainiak-mcp/src/tools/terminal.rs` — melhorar mensagens de erro
- `crates/brainiak-terminal/Cargo.toml` — verificar build
- `crates/brainiak-terminal/src/main.rs` — verificar funcionalidade

**Problem:**
As 4 tools de terminal (`terminal_run`, `terminal_output`, `terminal_list`, `terminal_stop`) falham com `brainiak-terminal: program not found`. O binário não está instalado no PATH.

**Solution:**

#### Pesquisa base

- **MCP spec 2025-06-18**: tools são model-controlled com human-in-the-loop; servers devem validar inputs, implementar access controls, rate-limit, e sanitizar outputs
- **Security best practices**: command allowlists, structured output via `outputSchema`, audit logging de todas invocações
- **Process lifecycle**: start/list/stop/get_output é o padrão para gerenciamento de processos longos

#### 1. Instalar o binário

```powershell
# Verificar se o script existe
if (Test-Path "scripts/install-terminal.ps1") {
    pwsh -File scripts/install-terminal.ps1
} else {
    # Build manual
    cargo build --release -p brainiak-terminal
    # Copiar para local no PATH
    Copy-Item "target/release/brainiak-terminal.exe" "$env:USERPROFILE/.brainiak/bin/"
}
```

#### 2. Mensagens de erro amigáveis

Em vez de:

```
internal error: failed to run brainiak-terminal: program not found
```

Retornar:

```json
{
  "isError": true,
  "content": [
    {
      "type": "text",
      "text": "brainiak-terminal binary not installed. Run 'scripts/install-terminal.ps1' to install, or use 'cargo build -p brainiak-terminal' and add to PATH."
    }
  ]
}
```

#### 3. Structured output para terminal results

```rust
#[derive(Serialize)]
struct TerminalResult {
    exit_code: i32,
    stdout: String,
    stderr: String,
    duration_ms: u64,
    session_id: Option<String>,
}
```

#### 4. Command allowlist (security)

Implementar validação de comandos contra uma allowlist configurável. Nunca aceitar comandos shell arbitrários sem validação.

#### 5. Audit logging

Logar cada invocação de terminal com: tool name, command hash, timestamp, exit code, duration.

**Acceptance:**

- [ ] `brainiak-terminal` binário instalado e no PATH
- [ ] `terminal_run` executa comando e retorna stdout/stderr/exit_code
- [ ] `terminal_list` lista sessões ativas
- [ ] `terminal_output` retorna output de sessão específica
- [ ] `terminal_stop` para sessão ativa
- [ ] Mensagem de erro amigável quando binário não encontrado
- [ ] `cargo check --workspace` passa

---

### MCP-5804: Corrigir serialização do find_file_by_intent

**Priority:** P0
**Type:** Bug fix
**Effort:** S (2h)
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs` — corrigir mapeamento de campos
- `crates/brainiak-retrieval/src/lib.rs` — verificar struct de resultado

**Problem:**
`find_file_by_intent` retorna 3 arquivos mas com `path` e `score` vazios (strings vazias em vez dos valores reais). Bug de serialização — campos não mapeados corretamente do resultado interno para a resposta JSON.

**Solution:**

#### Pesquisa base

- **Rust serde**: nunca construir JSON manualmente; sempre usar `serde_json::to_value()` ou derive `Serialize`
- **MCP `structuredContent`**: usar `outputSchema` para validar estrutura de resposta

#### Diagnóstico

1. Verificar a struct interna de resultado (provavelmente `FileIntentResult` ou similar)
2. Verificar como os campos são mapeados para a resposta MCP
3. Provável causa: campos nomeados diferentemente (ex: `file_path` vs `path`, `relevance_score` vs `score`) ou struct intermediária sem `#[derive(Serialize)]`

#### Fix

```rust
#[derive(Serialize)]
struct FileIntentResult {
    path: String,           // era vazio — garantir que é preenchido
    score: f64,             // era vazio — garantir que é preenchido
    matched_symbols: Vec<String>,
    reason: String,
}
```

Garantir que o mapeamento interno → resposta usa `serde_json::to_value()` e não construção manual.

**Acceptance:**

- [ ] `find_file_by_intent` retorna `path` e `score` preenchidos
- [ ] `score` é um número float (não string vazia)
- [ ] `path` é o caminho relativo do arquivo
- [ ] `cargo test -p brainiak-mcp` passa
- [ ] `cargo check --workspace` passa

---

## 4. Story Points

| Ticket    | Points | Owner | Wave                                                            |
| --------- | ------ | ----- | --------------------------------------------------------------- |
| MCP-5801  | 12     | —     | 1 (independente — XL: registry + 11 backends + dynamic loading) |
| MCP-5802  | 5      | —     | 1 (independente)                                                |
| MCP-5803  | 4      | —     | 1 (independente)                                                |
| MCP-5804  | 2      | —     | 1 (independente)                                                |
| **Total** | **23** |       |                                                                 |

---

## 5. Dependency Map

```
Wave 1 (parallel): MCP-5801, MCP-5802, MCP-5803, MCP-5804
  — Todos independentes (diferentes crates/arquivos)
  — MCP-5801 modifica brainiak-ast
  — MCP-5802 modifica brainiak-mcp/tools/context.rs + brainiak-retrieval
  — MCP-5803 modifica brainiak-mcp/tools/terminal.rs + scripts
  — MCP-5804 modifica brainiak-mcp/tools/files.rs
  — Max 2 paralelos (limite Umans), usar DeepSeek V4 Flash para 3º/4º
```

---

## 6. What Was Deferred

| Item                                                                      | Reason                                                                                                                       | Next Sprint |
| ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | ----------- |
| `syn` backend para transformações Rust semânticas                         | Complexidade adicional, tree-sitter resolve os bugs críticos                                                                 | Sprint 59+  |
| `sampling/createMessage` MCP client-side                                  | Requer cliente MCP com suporte a sampling (VS Code Copilot pode não suportar ainda)                                          | Sprint 59+  |
| LSP integration para symbol resolution                                    | Complexidade alta, requer language server rodando                                                                            | Backlog     |
| Incremental parsing para file watcher                                     | Otimização, não bloqueia funcionalidade                                                                                      | Sprint 59+  |
| Wasm grammar loading (`.wasm`)                                            | Sandbox seguro para grammars de terceiros, mas requer wasmtime dependency                                                    | Backlog     |
| `inventory` crate para auto-registro compile-time                         | Permite que crates de terceiros registrem linguagens sem `register_language()` explícito, mas adiciona complexidade de build | Backlog     |
| YAML config para linguagens customizadas (estilo ast-grep `sgconfig.yml`) | Permite definir linguagens via config file sem código, mas requer design de schema                                           | Backlog     |

---

## 7. Research References

| Topic                 | Source                                            | Key Finding                                                                                     |
| --------------------- | ------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| tree-sitter           | Brunsfeld (2018), tree-sitter.github.io           | Incremental parsing, error recovery, 100+ grammars                                              |
| ast-grep              | ast-grep.github.io                                | `Language` trait + `SupportLang` enum + `DynamicLang` (libloading) — 20+ linguagens em produção |
| SCIP (Sourcegraph)    | github.com/sourcegraph/scip                       | `Symbol.Kind` enum com 70+ values — referência para taxonomia unificada                         |
| tree-sitter-loader    | docs.rs/tree-sitter-loader                        | Runtime grammar discovery and loading                                                           |
| rust-analyzer         | rowan crate, rust-analyzer RFC #2256              | Lossless syntax trees, red-green tree architecture                                              |
| Aider repo map        | aider.chat/2023/10/22/repomap.html                | tree-sitter + graph ranking (PageRank-like)                                                     |
| MCP sampling          | MCP spec 2025-06-18                               | `sampling/createMessage` para server→client LLM delegation                                      |
| MCP structuredContent | MCP spec 2025-06-18                               | `outputSchema` para machine-parseable results                                                   |
| RRF fusion            | Cormack et al. (2009), Qdrant/Pinecone            | k=60 empirically optimal, linear combination doesn't work                                       |
| Long context          | Infini-attention (Google, 2024, arXiv:2404.07143) | Compressive memory for infinite context                                                         |
| Cursor context        | cursor.com/docs                                   | Selective retrieval even with 200k-1M token windows                                             |
| git2 crate            | docs.rs/git2                                      | Status bitflags, `intersects()` for is_dirty/is_staged                                          |
| SQLite FTS5           | sqlite.org/fts5.html                              | Triggers before data, `rebuild` command for late triggers                                       |

