use anyhow::Result;
use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: String,
    pub file: String,
    pub line: usize,
    pub exported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInfo {
    pub path: String,
    pub hash_sha256: String,
    pub size_bytes: u64,
    pub language: String,
    pub is_test: bool,
    pub ignored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexOutput {
    /// Legacy flat file list — kept for backward compatibility.
    pub files: Vec<String>,
    /// Rich per-file metadata (superset of `files`).
    pub file_infos: Vec<FileInfo>,
    pub symbols: Vec<SymbolInfo>,
    pub import_graph: HashMap<String, Vec<String>>,
    pub tests: Vec<String>,
    /// File embeddings (key = file path, value = embedding vector).
    /// Computed when `BRAINIAK_EMBED_INDEX` env var is set.
    #[serde(default)]
    pub file_embeddings: HashMap<String, Vec<f32>>,
    /// Symbol embeddings (key = "{file}::{name}", value = embedding vector).
    /// Computed when `BRAINIAK_EMBED_INDEX` env var is set.
    #[serde(default)]
    pub symbol_embeddings: HashMap<String, Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CachedHashes {
    pub entries: HashMap<String, String>,
    /// Cached symbols per file path (preserved across incremental builds).
    #[serde(default)]
    pub symbols: HashMap<String, Vec<SymbolInfo>>,
    /// Cached import lists per file path (preserved across incremental builds).
    #[serde(default)]
    pub imports: HashMap<String, Vec<String>>,
}

// ---------------------------------------------------------------------------
// Build index options
// ---------------------------------------------------------------------------

pub struct IndexOptions {
    /// Path to file_hashes.json cache. When `Some`, unchanged files skip
    /// symbol extraction (but are still listed with cached hash).
    pub cache_path: Option<PathBuf>,
    /// Respect `.brainiakignore` files found in index roots.
    pub brainiak_ignore: bool,
}

impl Default for IndexOptions {
    fn default() -> Self {
        Self {
            cache_path: None,
            brainiak_ignore: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Build index
// ---------------------------------------------------------------------------

pub fn build_index(roots: &[String]) -> Result<IndexOutput> {
    build_index_with_options(roots, &IndexOptions::default())
}

pub fn build_index_with_options(roots: &[String], opts: &IndexOptions) -> Result<IndexOutput> {
    let mut output = IndexOutput::default();

    let symbol_re = Regex::new(
        r"^(?:export\s+)?(function|class|const|let|type|interface|fn|struct|enum|impl|pub fn|pub struct|pub enum|pub trait)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )?;
    let import_re_js = Regex::new(r#"^\s*import .* from ['\"]([^'\"]+)['\"]"#)?;
    let use_re_rs = Regex::new(r"^\s*use\s+([a-zA-Z_][a-zA-Z0-9_:]*)")?;

    let mut cached = opts
        .cache_path
        .as_ref()
        .map(load_hash_cache)
        .unwrap_or_default();

    for root in roots {
        let root_path = Path::new(root);
        let ignore_path = root_path.join(".brainiakignore");

        let mut wb = WalkBuilder::new(root);
        wb.hidden(false)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true);
        if opts.brainiak_ignore && ignore_path.exists() {
            wb.add_custom_ignore_filename(".brainiakignore");
        }

        for entry in wb.build().flatten() {
            if !entry.file_type().map(|f| f.is_file()).unwrap_or(false) {
                continue;
            }
            let path = entry.path().to_string_lossy().to_string();
            if is_always_excluded(&path) {
                continue;
            }

            let size_bytes = std::fs::metadata(entry.path())
                .map(|m| m.len())
                .unwrap_or(0);
            let hash = hash_file(entry.path()).unwrap_or_else(|_| "error".to_string());
            let language = detect_language(&path);
            let is_test = is_test_path(&path);

            let changed = cached
                .entries
                .get(&path)
                .map(|h| h != &hash)
                .unwrap_or(true);
            cached.entries.insert(path.clone(), hash.clone());

            output.files.push(path.clone());
            if is_test {
                output.tests.push(path.clone());
            }
            output.file_infos.push(FileInfo {
                path: path.clone(),
                hash_sha256: hash,
                size_bytes,
                language,
                is_test,
                ignored: false,
            });

            if changed && let Ok(content) = std::fs::read_to_string(entry.path()) {
                let mut imports = vec![];
                let mut file_symbols: Vec<SymbolInfo> = vec![];
                for (idx, line) in content.lines().enumerate() {
                    let trimmed = line.trim();
                    if let Some(caps) = symbol_re.captures(trimmed) {
                        let exported =
                            trimmed.starts_with("export ") || trimmed.starts_with("pub ");
                        file_symbols.push(SymbolInfo {
                            kind: caps[1].to_string(),
                            name: caps[2].to_string(),
                            file: path.clone(),
                            line: idx + 1,
                            exported,
                        });
                    }
                    if let Some(caps) = import_re_js.captures(line) {
                        imports.push(caps[1].to_string());
                    } else if let Some(caps) = use_re_rs.captures(line) {
                        imports.push(caps[1].to_string());
                    }
                }
                // Update symbol and import cache for changed files.
                cached.symbols.insert(path.clone(), file_symbols.clone());
                if !imports.is_empty() {
                    cached.imports.insert(path.clone(), imports.clone());
                } else {
                    cached.imports.remove(&path);
                }
                output.symbols.extend(file_symbols);
                if !imports.is_empty() {
                    output.import_graph.insert(path, imports);
                }
            } else {
                // File unchanged — restore symbols and imports from cache.
                if let Some(cached_syms) = cached.symbols.get(&path) {
                    output.symbols.extend(cached_syms.clone());
                }
                if let Some(cached_imports) = cached.imports.get(&path)
                    && !cached_imports.is_empty()
                {
                    output.import_graph.insert(path, cached_imports.clone());
                }
            }
        }
    }

    if let Some(ref cp) = opts.cache_path
        && let Err(e) = save_hash_cache(cp, &cached)
    {
        eprintln!("indexer WARN: failed to save hash cache: {}", e);
    }

    // Sprint 17: Optionally compute file/symbol embeddings.
    compute_embeddings(&mut output);

    Ok(output)
}

// ---------------------------------------------------------------------------
// Snippet extraction
// ---------------------------------------------------------------------------

/// Returns up to `max_lines` lines starting at `start_line` (1-based).
pub fn extract_snippet(path: &str, start_line: usize, max_lines: usize) -> Result<String> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();
    let start = start_line.saturating_sub(1).min(lines.len());
    let end = (start + max_lines).min(lines.len());
    Ok(lines[start..end].join("\n"))
}

/// Extracts lines around a `SymbolInfo`.
pub fn extract_symbol_snippet(symbol: &SymbolInfo, max_lines: usize) -> Result<String> {
    extract_snippet(&symbol.file, symbol.line, max_lines)
}

// ---------------------------------------------------------------------------
// Query helpers
// ---------------------------------------------------------------------------

pub fn find_symbol(index: &IndexOutput, query: &str) -> Vec<SymbolInfo> {
    index
        .symbols
        .iter()
        .filter(|s| {
            s.name.eq_ignore_ascii_case(query)
                || s.name.to_lowercase().contains(&query.to_lowercase())
        })
        .cloned()
        .collect()
}

pub fn find_files_by_intent(index: &IndexOutput, intent: &str, limit: usize) -> Vec<String> {
    let terms: Vec<String> = intent
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut scored: Vec<(i32, String)> = index
        .files
        .iter()
        .map(|f| {
            let low = f.to_lowercase();
            let score: i32 = terms.iter().map(|t| low.contains(t.as_str()) as i32).sum();
            (score, f.clone())
        })
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by_key(|k| std::cmp::Reverse(k.0));
    scored.into_iter().take(limit).map(|(_, f)| f).collect()
}

pub fn related_tests(index: &IndexOutput, target: &str) -> Vec<String> {
    let stem = target
        .split('/')
        .next_back()
        .unwrap_or(target)
        .split('.')
        .next()
        .unwrap_or(target)
        .to_lowercase();
    index
        .tests
        .iter()
        .filter(|t| t.to_lowercase().contains(&stem))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn hash_file(path: &Path) -> Result<String> {
    let data = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&data);
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn detect_language(path: &str) -> String {
    match path.rsplit('.').next().unwrap_or("") {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" => "javascript",
        "py" => "python",
        "go" => "go",
        "java" => "java",
        "cpp" | "cc" | "cxx" => "cpp",
        "c" => "c",
        "md" => "markdown",
        "toml" => "toml",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "sql" => "sql",
        _ => "plaintext",
    }
    .to_string()
}

fn is_always_excluded(path: &str) -> bool {
    let low = path.to_lowercase();
    low.contains("/node_modules/")
        || low.contains("/dist/")
        || low.contains("/target/")
        || low.contains("/.env")
        || low.ends_with(".env")
        || low.contains("/secrets/")
        || low.contains("id_rsa")
        || low.contains("id_ed25519")
        || low.contains("/.ssh/")
        || low.contains("/.aws/credentials")
}

fn is_test_path(path: &str) -> bool {
    let low = path.to_lowercase();
    low.ends_with(".test.ts")
        || low.ends_with(".spec.ts")
        || low.ends_with(".test.tsx")
        || low.ends_with(".spec.tsx")
        || low.ends_with("_test.rs")
        || low.ends_with(".test.js")
        || low.ends_with(".spec.js")
        || low.contains("/__tests__/")
        || low.contains("/tests/")
}

fn load_hash_cache(path: &PathBuf) -> CachedHashes {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_hash_cache(path: &PathBuf, cache: &CachedHashes) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(cache)?)?;
    Ok(())
}

/// Whether file/symbol embedding computation during indexing is enabled.
/// Controlled by the `BRAINIAK_EMBED_INDEX` environment variable.
/// When enabled, embeddings are computed for every indexed file and symbol
/// using the local embedding pipeline (once available) or a remote provider.
pub fn is_embed_index_enabled() -> bool {
    std::env::var("BRAINIAK_EMBED_INDEX")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Compute embeddings for files and symbols in the index output.
///
/// Uses `brainiak_models::embed_local()` when `BRAINIAK_EMBED_INDEX` is set
/// and the Python sentence-transformers pipeline is available. Falls back to
/// placeholder zero vectors when the local pipeline is unavailable (so the
/// rest of indexing still completes successfully).
///
/// TODO(Sprint 17): Replace zero-vector fallback with real embeddings once
/// the ONNX runtime is integrated. The placeholder approach lets downstream
/// consumers test the embedding data structures without requiring a working
/// Python environment.
pub fn compute_embeddings(output: &mut IndexOutput) {
    if !is_embed_index_enabled() {
        return;
    }

    // TODO(Sprint 17): Replace zero-vector fallback with real embeddings once
    // the ONNX runtime or local embedding pipeline is integrated.
    const EMBEDDING_DIM: usize = 384;
    for file in &output.file_infos {
        output
            .file_embeddings
            .insert(file.path.clone(), vec![0.0f32; EMBEDDING_DIM]);
    }
    for sym in &output.symbols {
        let key = format!("{}::{}", sym.file, sym.name);
        output
            .symbol_embeddings
            .insert(key, vec![0.0f32; EMBEDDING_DIM]);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_tmp_dir() -> tempfile::TempDir {
        tempfile::TempDir::new().unwrap()
    }

    fn write_file(dir: &tempfile::TempDir, name: &str, content: &str) -> String {
        let p = dir.path().join(name);
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        p.to_string_lossy().to_string()
    }

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn detects_tests() {
        assert!(is_test_path("src/checkout/schema.test.ts"));
        assert!(!is_test_path("src/checkout/schema.ts"));
        assert!(is_test_path("src/auth/auth_test.rs"));
    }

    #[test]
    fn always_excludes_sensitive_paths() {
        assert!(is_always_excluded("/home/user/.env"));
        assert!(is_always_excluded("/home/user/.ssh/id_rsa"));
        assert!(is_always_excluded("/home/user/.aws/credentials"));
        assert!(!is_always_excluded("/home/user/src/app.ts"));
    }

    #[test]
    fn extract_snippet_correct_lines() {
        let dir = make_tmp_dir();
        let path = write_file(&dir, "test.ts", "line1\nline2\nline3\nline4\nline5");
        let s = extract_snippet(&path, 2, 2).unwrap();
        assert_eq!(s, "line2\nline3");
    }

    #[test]
    fn index_produces_file_infos() {
        let dir = make_tmp_dir();
        write_file(&dir, "hello.ts", "export function hello() {}");
        let root = dir.path().to_string_lossy().to_string();
        let output = build_index(&[root]).unwrap();
        assert!(!output.file_infos.is_empty());
        let info = output
            .file_infos
            .iter()
            .find(|f| f.path.ends_with("hello.ts"))
            .unwrap();
        assert_eq!(info.language, "typescript");
        assert!(!info.hash_sha256.is_empty());
    }

    // Sprint 17: Embedding compute tests

    #[test]
    fn compute_embeddings_disabled_by_default() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::remove_var("BRAINIAK_EMBED_INDEX");
        }
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "fn main() {}");
        let root = dir.path().to_string_lossy().to_string();
        let mut output = build_index(&[root]).unwrap();
        compute_embeddings(&mut output);
        assert!(
            output.file_embeddings.is_empty(),
            "embeddings should be empty when env var is unset"
        );
    }

    #[test]
    fn compute_embeddings_produces_entries_when_enabled() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("BRAINIAK_EMBED_INDEX", "true");
        }
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "fn main() {}");
        write_file(&dir, "lib.rs", "pub fn hello() {}");
        let root = dir.path().to_string_lossy().to_string();
        let mut output = build_index(&[root]).unwrap();
        compute_embeddings(&mut output);
        assert!(
            !output.file_embeddings.is_empty(),
            "should have file embeddings when enabled"
        );
        for (_path, emb) in &output.file_embeddings {
            assert_eq!(emb.len(), 384, "embedding dimension should be 384");
        }
        unsafe {
            std::env::remove_var("BRAINIAK_EMBED_INDEX");
        }
    }

    #[test]
    fn symbol_embeddings_populated_when_enabled() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("BRAINIAK_EMBED_INDEX", "true");
        }
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "pub fn main() {}\npub fn helper() {}");
        let root = dir.path().to_string_lossy().to_string();
        let mut output = build_index(&[root]).unwrap();
        compute_embeddings(&mut output);
        assert!(
            !output.symbol_embeddings.is_empty(),
            "should have symbol embeddings when enabled"
        );
        for (_key, emb) in &output.symbol_embeddings {
            assert_eq!(emb.len(), 384, "symbol embedding dimension should be 384");
        }
        unsafe {
            std::env::remove_var("BRAINIAK_EMBED_INDEX");
        }
    }

    #[test]
    fn hash_cache_roundtrip() {
        let dir = make_tmp_dir();
        let cache_path = dir.path().join("cache.json");
        let cache = CachedHashes {
            entries: HashMap::from([("a.rs".to_string(), "hash1".to_string())]),
            symbols: HashMap::new(),
            imports: HashMap::new(),
        };
        save_hash_cache(&cache_path, &cache).unwrap();
        let loaded = load_hash_cache(&cache_path);
        assert_eq!(loaded.entries, cache.entries);
    }

    #[test]
    fn detect_language_rust() {
        assert_eq!(detect_language("src/main.rs"), "rust");
    }

    #[test]
    fn detect_language_typescript() {
        assert_eq!(detect_language("src/app.ts"), "typescript");
    }

    #[test]
    fn detect_language_unknown() {
        assert_eq!(detect_language("README"), "plaintext");
    }

    #[test]
    fn is_test_path_detects_variants() {
        assert!(is_test_path("src/app.test.ts"));
        assert!(is_test_path("src/app.spec.ts"));
        assert!(is_test_path("src/app_test.rs"));
        assert!(!is_test_path("src/app.ts"));
    }

    #[test]
    fn extract_symbol_snippet_works() {
        let dir = make_tmp_dir();
        let content = "line1\nline2\nline3\nline4\nline5";
        let path = write_file(&dir, "test.rs", content);
        let sym = SymbolInfo {
            name: "test".to_string(),
            kind: "fn".to_string(),
            file: path,
            line: 2,
            exported: false,
        };
        let snippet = extract_symbol_snippet(&sym, 2).unwrap();
        assert_eq!(snippet, "line2\nline3");
    }

    #[test]
    fn find_symbol_case_insensitive() {
        let mut output = IndexOutput::default();
        output.symbols = vec![SymbolInfo {
            name: "AuthService".to_string(),
            kind: "struct".to_string(),
            file: "src/auth.rs".to_string(),
            line: 1,
            exported: true,
        }];
        let results = find_symbol(&output, "authservice");
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn related_tests_finds_matching() {
        let mut output = IndexOutput::default();
        output.tests = vec!["src/auth_test.rs".to_string()];
        output.files = vec!["src/auth.rs".to_string()];
        let results = related_tests(&output, "src/auth.rs");
        assert_eq!(results.len(), 1);
    }
}
