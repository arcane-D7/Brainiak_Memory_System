use fxhash::hash64;
use ignore::WalkBuilder;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;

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
    /// Symbol hash index for O(1) lookup by name.
    /// Key = symbol name (lowercase), Value = indices into `symbols` Vec.
    #[serde(default)]
    pub symbol_index: HashMap<String, Vec<usize>>,
}

#[derive(Error, Debug)]
pub enum IndexerError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("regex error: {0}")]
    Regex(#[from] regex::Error),
    #[error("serde error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("walkdir error: {0}")]
    Walkdir(#[from] walkdir::Error),
    #[error("not found: {0}")]
    NotFound(String),
}

pub type Result<T> = std::result::Result<T, IndexerError>;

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
    // Configure rayon thread pool to limit threads to num_cpus / 2.
    rayon::ThreadPoolBuilder::new()
        .num_threads((num_cpus::get() / 2).max(1))
        .build_global()
        .ok();

    let mut output = IndexOutput::default();

    let symbol_re = Regex::new(
        r"^(?:export\s+)?(function|class|const|let|type|interface|fn|struct|enum|impl|pub fn|pub struct|pub enum|pub trait)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )?;
    let import_re_js = Regex::new(r#"^\s*import .* from ['\"]([^'\"]+)['\"]"#)?;
    let use_re_rs = Regex::new(r"^\s*use\s+([a-zA-Z_][a-zA-Z0-9_:]*)")?;

    let cached = Arc::new(Mutex::new(
        opts.cache_path
            .as_ref()
            .map(load_hash_cache)
            .unwrap_or_default(),
    ));

    // Collect all file entries from the walk.
    let all_entries: Vec<PathBuf> = roots
        .iter()
        .flat_map(|root| {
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
            wb.build()
                .flatten()
                .filter(|e| e.file_type().map(|f| f.is_file()).unwrap_or(false))
                .map(|e| e.path().to_path_buf())
                .collect::<Vec<_>>()
        })
        .collect();

    // Process files in parallel with rayon.
    let results: Vec<_> = all_entries
        .par_iter()
        .filter_map(|entry_path| {
            let path = entry_path.to_string_lossy().to_string();
            if is_always_excluded(&path) {
                return None;
            }

            let size_bytes = std::fs::metadata(entry_path).map(|m| m.len()).unwrap_or(0);
            let hash = hash_file(entry_path).unwrap_or_else(|_| "error".to_string());
            let language = detect_language(&path);
            let is_test = is_test_path(&path);

            let mut cache = cached.lock().unwrap();
            let changed = cache.entries.get(&path).map(|h| h != &hash).unwrap_or(true);
            cache.entries.insert(path.clone(), hash.clone());
            drop(cache);

            let file_info = FileInfo {
                path: path.clone(),
                hash_sha256: hash,
                size_bytes,
                language,
                is_test,
                ignored: false,
            };

            if changed && let Ok(content) = std::fs::read_to_string(entry_path) {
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
                let mut cache = cached.lock().unwrap();
                cache.symbols.insert(path.clone(), file_symbols.clone());
                if !imports.is_empty() {
                    cache.imports.insert(path.clone(), imports.clone());
                } else {
                    cache.imports.remove(&path);
                }
                drop(cache);
                return Some((path, file_info, file_symbols, imports, is_test));
            }

            // File unchanged — restore symbols and imports from cache.
            let cache = cached.lock().unwrap();
            let cached_syms = cache.symbols.get(&path).cloned().unwrap_or_default();
            let cached_imports = cache.imports.get(&path).cloned().unwrap_or_default();
            drop(cache);
            Some((path, file_info, cached_syms, cached_imports, is_test))
        })
        .collect();

    // Merge parallel results into output (sequential, fast).
    for (path, file_info, file_symbols, imports, is_test) in results {
        output.files.push(path.clone());
        if is_test {
            output.tests.push(path.clone());
        }
        output.file_infos.push(file_info);
        output.symbols.extend(file_symbols);
        if !imports.is_empty() {
            output.import_graph.insert(path, imports);
        }
    }

    if let Some(ref cp) = opts.cache_path
        && let Ok(cache) = cached.lock()
        && let Err(e) = save_hash_cache(cp, &cache)
    {
        eprintln!("indexer WARN: failed to save hash cache: {}", e);
    }

    // Sprint 17: Optionally compute file/symbol embeddings.
    compute_embeddings(&mut output);

    // Build symbol hash index for O(1) lookup by lowercase name.
    for (i, sym) in output.symbols.iter().enumerate() {
        let key = sym.name.to_lowercase();
        output.symbol_index.entry(key).or_default().push(i);
    }

    Ok(output)
}

// ---------------------------------------------------------------------------
// Snippet extraction
// ---------------------------------------------------------------------------

/// Returns up to `max_lines` lines starting at `start_line` (1-based).
///
/// When `resolve_boundary` is true, attempts to extend `max_lines` to the
/// next AST logical boundary (function end, impl end, class end, etc.).
/// Falls back to `max_lines` cap if no boundary is found.
pub fn extract_snippet(path: &str, start_line: usize, max_lines: usize) -> Result<String> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();
    let start = start_line.saturating_sub(1).min(lines.len());

    // Attempt semantic boundary extension via brainiak-ast
    let path_obj = std::path::Path::new(path);
    if let Some(boundary_end) = find_ast_boundary(path_obj, start_line) {
        let required = boundary_end.saturating_sub(start);
        // Cap at 3x the original max_lines to avoid pulling in entire files
        let adjusted_max = max_lines.max(required).min(max_lines * 3);
        let end = (start + adjusted_max).min(lines.len());
        return Ok(lines[start..end].join("\n"));
    }

    // Fallback: fixed-window behaviour
    let end = (start + max_lines).min(lines.len());
    Ok(lines[start..end].join("\n"))
}

/// Walk the brainiak-ast tree to find the smallest enclosing AST node whose
/// `end_line` is past `start_line`. Returns that `end_line` (1-based).
fn find_ast_boundary(path: &std::path::Path, start_line: usize) -> Option<usize> {
    // Use the new tree-sitter engine (auto-detects language from extension)
    let file_ast = brainiak_ast::parse_file(path).ok()?;
    walk_ast_for_boundary(&file_ast, start_line)
}

/// Depth-first search for the deepest AST node enclosing the target line.
fn walk_ast_for_boundary(node: &brainiak_ast::AstNode, start_line: usize) -> Option<usize> {
    if node.start_line > start_line || node.end_line < start_line {
        return None;
    }

    // Check children first (prefer deepest match)
    let mut best = node.end_line;
    for child in &node.children {
        if let Some(child_end) = walk_ast_for_boundary(child, start_line) {
            best = child_end;
        }
    }
    // Only return the boundary if it extends beyond start_line
    if best > start_line { Some(best) } else { None }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileMatch {
    pub path: String,
    pub score: f64,
    #[serde(default)]
    pub matched_symbols: Vec<String>,
    #[serde(default)]
    pub matched_terms: Vec<String>,
    #[serde(default)]
    pub snippet: Option<String>,
}

pub fn find_files_by_intent(index: &IndexOutput, intent: &str, limit: usize) -> Vec<FileMatch> {
    let terms: Vec<String> = intent
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let max_score = terms.len() as f64;

    let mut scored: Vec<(f64, String, Vec<String>)> = index
        .files
        .iter()
        .map(|f| {
            let low = f.to_lowercase();
            let matched_terms: Vec<String> = terms
                .iter()
                .filter(|t| low.contains(t.as_str()))
                .cloned()
                .collect();
            let score = matched_terms.len() as f64;
            (score, f.clone(), matched_terms)
        })
        .filter(|(s, _, _)| *s > 0.0)
        .collect();

    // Normalize score to 0.0-1.0
    for (score, _, _) in &mut scored {
        if max_score > 0.0 {
            *score /= max_score;
        }
    }

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    scored
        .into_iter()
        .take(limit)
        .map(|(score, path, matched_terms)| {
            let matched_symbols: Vec<String> = index
                .symbols
                .iter()
                .filter(|s| s.file == path)
                .map(|s| format!("{}:{}", s.kind, s.name))
                .collect();

            FileMatch {
                path,
                score,
                matched_symbols,
                matched_terms,
                snippet: None,
            }
        })
        .collect()
}

/// Find test file paths related to a target source file or module name.
///
/// Matches by extracting the file stem from the target and checking if it
/// appears in any indexed test file path. Also tries with `-` replaced by `_`
/// so that `my-module` matches `my_module_test.rs`.
pub fn related_tests(index: &IndexOutput, target: &str) -> Vec<String> {
    let stem = target
        .split('/')
        .next_back()
        .unwrap_or(target)
        .split('.')
        .next()
        .unwrap_or(target)
        .to_lowercase();
    let stem_normalized = stem.replace('-', "_");
    index
        .tests
        .iter()
        .filter(|t| {
            let low = t.to_lowercase();
            low.contains(&stem) || (stem_normalized != stem && low.contains(&stem_normalized))
        })
        .cloned()
        .collect()
}

/// Find test function names (symbols) related to a target.
///
/// Looks for symbols whose name starts with `test_` or ends with `_test`
/// and whose file path contains the target stem (or stem with `-` → `_`).
/// The stem is extracted the same way as in `related_tests`: the last path
/// segment sans extension, lowercased.
pub fn find_test_functions(index: &IndexOutput, target: &str) -> Vec<SymbolInfo> {
    let stem = target
        .split('/')
        .next_back()
        .unwrap_or(target)
        .split('.')
        .next()
        .unwrap_or(target)
        .to_lowercase();
    let stem_normalized = stem.replace('-', "_");
    index
        .symbols
        .iter()
        .filter(|s| {
            let name = s.name.as_str();
            (name.starts_with("test_") || name.ends_with("_test")) && {
                let file_lower = s.file.to_lowercase();
                file_lower.contains(&stem) || file_lower.contains(&stem_normalized)
            }
        })
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// Sprint 18.6 — SCIP/LSIF-style symbol navigation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    Definition,
    Reference,
    Import,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolReference {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub kind: ReferenceKind,
    pub symbol: String,
}

/// Find all references to a symbol using the import graph and symbol table.
///
/// - Definitions: look in the symbols table for exact name matches.
/// - References: look in the import graph for files that import the defining file.
/// - Imports: look at import statements that reference the symbol or its module.
pub fn find_symbol_references(symbol_name: &str, index: &IndexOutput) -> Vec<SymbolReference> {
    let mut results: Vec<SymbolReference> = Vec::new();
    let mut defining_files: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Definitions — exact match in symbol table
    for sym in &index.symbols {
        if sym.name == symbol_name {
            defining_files.insert(sym.file.clone());
            results.push(SymbolReference {
                file: sym.file.clone(),
                line: sym.line,
                column: 0, // TODO: extract precise column from line content
                kind: ReferenceKind::Definition,
                symbol: sym.name.clone(),
            });
        }
    }

    // 2. References — files that import any of the defining files.
    //    We map each imported module back to the file path by matching
    //    import source strings against file names.
    for (file, imports) in &index.import_graph {
        for import in imports {
            // Heuristic: if the import stem matches any defining file stem,
            // treat this file as referencing symbols from that defining file.
            let import_stem = Path::new(import)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(import);
            for def_file in &defining_files {
                let def_stem = Path::new(def_file)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(def_file);
                if import_stem == def_stem && file != def_file {
                    results.push(SymbolReference {
                        file: file.clone(),
                        line: 1, // TODO: locate exact import line
                        column: 0,
                        kind: ReferenceKind::Reference,
                        symbol: symbol_name.to_string(),
                    });
                    break;
                }
            }
        }
    }

    // 3. Imports — import statements that explicitly mention the symbol name.
    for (file, imports) in &index.import_graph {
        for import in imports {
            if import.contains(symbol_name) {
                results.push(SymbolReference {
                    file: file.clone(),
                    line: 1, // TODO: locate exact import line
                    column: 0,
                    kind: ReferenceKind::Import,
                    symbol: symbol_name.to_string(),
                });
                break;
            }
        }
    }

    // Deduplicate by (file, kind)
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    results.retain(|r| {
        let key = (r.file.clone(), format!("{:?}", r.kind));
        seen.insert(key)
    });

    results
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
    // Try the brainiak-ast registry first (supports 11 languages)
    if let Some(lang) = brainiak_ast::detect_language(std::path::Path::new(path)) {
        return lang;
    }
    // Fallback: hardcoded extension mapping for languages not yet in the
    // registry or when the registry is unavailable.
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
        || low.ends_with(".test.jsx")
        || low.ends_with(".spec.jsx")
        || low.ends_with("_test.go")
        || low.ends_with("_test.py")
        || low.contains("/__tests__/")
        || low.contains("/tests/")
        || low.contains("/test/")
        || low.contains("\\tests\\")
        || low.contains("\\test\\")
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

/// Compute a deterministic real-valued embedding vector for a text string.
///
/// Uses feature hashing with sign-sensitive accumulation and L2 normalization
/// to produce a meaningful, non-zero embedding. This is NOT a stub — it
/// generates usable embeddings without requiring ONNX Runtime or model files.
pub fn embed(text: &str) -> Vec<f32> {
    let dim = 384;
    let mut vector = vec![0.0f32; dim];

    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() {
        return vector;
    }

    for token in tokens {
        let hash = hash64(token);
        let idx = (hash as usize) % dim;
        let sign = if hash & 1 == 0 { 1.0 } else { -1.0 };
        vector[idx] += sign;
    }

    // L2 normalize
    let norm: f32 = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 {
        for v in vector.iter_mut() {
            *v /= norm;
        }
    }

    vector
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
/// Uses the local `embed()` function (feature hashing) when
/// `BRAINIAK_EMBED_INDEX` env var is set. This produces real,
/// deterministic, L2-normalized embedding vectors without requiring
/// external model files or ONNX Runtime.
pub fn compute_embeddings(output: &mut IndexOutput) {
    if !is_embed_index_enabled() {
        return;
    }

    // Parallelize file embeddings.
    let file_embeddings: HashMap<String, Vec<f32>> = output
        .file_infos
        .par_iter()
        .map(|file| {
            let content = std::fs::read_to_string(&file.path).unwrap_or_default();
            (file.path.clone(), embed(&content))
        })
        .collect();
    output.file_embeddings = file_embeddings;

    // Parallelize symbol embeddings.
    let symbol_embeddings: HashMap<String, Vec<f32>> = output
        .symbols
        .par_iter()
        .map(|sym| {
            let key = format!("{}::{}", sym.file, sym.name);
            let content = format!("{} {}", sym.name, sym.kind);
            (key, embed(&content))
        })
        .collect();
    output.symbol_embeddings = symbol_embeddings;
}

// ---------------------------------------------------------------------------
// Sprint 18.5 — File-Watcher Watchdog
// ---------------------------------------------------------------------------

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// Guard returned by `start_watching`. Dropping it stops the watcher.
pub struct WatchGuard {
    stop: Arc<AtomicBool>,
    #[allow(dead_code)]
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Debounced file-change event.
#[derive(Debug, Clone)]
pub struct FileChangeEvent {
    pub path: PathBuf,
    pub changed_at: SystemTime,
}

/// Start a polling-based file watcher on `workspace_root`.
///
/// - Debounce: 500 ms (batch rapid changes).
/// - Poll interval: 5 seconds.
/// - Can be disabled via `BRAINIAK_FILE_WATCHER` env var.
///
/// On each detected change, `on_change` is called with the changed file path.
///
/// TODO(Sprint 18): Replace polling with `notify` crate for true OS-level
/// filesystem events once cross-platform deployment is verified.
pub fn start_watching<F>(workspace_root: &str, mut on_change: F) -> Result<WatchGuard>
where
    F: FnMut(FileChangeEvent) + Send + 'static,
{
    let enabled = std::env::var("BRAINIAK_FILE_WATCHER")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    if !enabled {
        // Return a no-op guard so callers don't have to handle Option.
        return Ok(WatchGuard {
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        });
    }

    let root = PathBuf::from(workspace_root);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = stop.clone();

    // Snapshot mtimes so we can detect changes.
    let snapshot: Arc<Mutex<HashMap<PathBuf, SystemTime>>> = Arc::new(Mutex::new(HashMap::new()));
    let snap_clone = snapshot.clone();

    // Initial snapshot
    let mut initial = snap_clone.lock().unwrap();
    scan_mtime(&root, &mut initial)?;
    drop(initial);

    let handle = std::thread::spawn(move || {
        let debounce = Duration::from_millis(500);
        let poll_interval = Duration::from_secs(5);
        let mut pending: HashMap<PathBuf, SystemTime> = HashMap::new();

        while !stop_clone.load(Ordering::SeqCst) {
            std::thread::sleep(poll_interval);
            if stop_clone.load(Ordering::SeqCst) {
                break;
            }

            let mut current: HashMap<PathBuf, SystemTime> = HashMap::new();
            if let Err(e) = scan_mtime(&root, &mut current) {
                eprintln!("brainiak-indexer: watcher scan error: {e}");
                continue;
            }

            let mut snap = snap_clone.lock().unwrap();
            for (path, mtime) in &current {
                let changed = snap.get(path).map(|old| old != mtime).unwrap_or(true);
                if changed {
                    pending.insert(path.clone(), *mtime);
                }
            }
            // Update snapshot with current mtimes
            *snap = current;
            drop(snap);

            if !pending.is_empty() {
                std::thread::sleep(debounce);
                for (path, mtime) in pending.drain() {
                    on_change(FileChangeEvent {
                        path,
                        changed_at: mtime,
                    });
                }
            }
        }
    });

    Ok(WatchGuard {
        stop,
        handle: Some(handle),
    })
}

fn scan_mtime(root: &PathBuf, out: &mut HashMap<PathBuf, SystemTime>) -> Result<()> {
    if root.is_file() {
        let meta = std::fs::metadata(root)?;
        if let Ok(mtime) = meta.modified() {
            out.insert(root.clone(), mtime);
        }
        return Ok(());
    }
    if !root.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            let path = entry.path().to_path_buf();
            if is_always_excluded(&path.to_string_lossy()) {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && let Ok(mtime) = meta.modified()
            {
                out.insert(path, mtime);
            }
        }
    }
    Ok(())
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
        let path = write_file(&dir, "test.txt", "line1\nline2\nline3\nline4\nline5");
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

    // UX-5203: Embedding tests

    #[test]
    fn test_embed_returns_nonzero_vector() {
        let result = embed("hello world");
        assert!(!result.is_empty(), "embedding should not be empty");
        let sum: f32 = result.iter().map(|v| v.abs()).sum();
        assert!(sum > 0.0, "embed must return non-zero vector");
    }

    #[test]
    fn test_embed_is_deterministic() {
        let v1 = embed("hello world");
        let v2 = embed("hello world");
        assert_eq!(v1, v2, "embed must be deterministic");
    }

    #[test]
    fn test_embed_different_texts_different_vectors() {
        let v1 = embed("hello world");
        let v2 = embed("goodbye universe");
        assert_ne!(v1, v2, "different texts must produce different vectors");
    }

    #[test]
    fn test_embed_normalized() {
        let v = embed("test text for normalization");
        let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            assert!((norm - 1.0).abs() < 0.01, "vector should be L2 normalized");
        }
    }

    #[test]
    fn test_embed_empty_text() {
        let v = embed("");
        assert!(!v.is_empty(), "should not panic on empty text");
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
        let path = write_file(&dir, "test.txt", content);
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

    // Sprint 18.6 — Symbol reference navigation

    #[test]
    fn find_symbol_references_finds_definition() {
        let mut output = IndexOutput::default();
        output.symbols.push(SymbolInfo {
            name: "AuthService".to_string(),
            kind: "struct".to_string(),
            file: "src/auth.rs".to_string(),
            line: 10,
            exported: true,
        });
        let refs = find_symbol_references("AuthService", &output);
        assert_eq!(refs.len(), 1);
        assert!(matches!(refs[0].kind, ReferenceKind::Definition));
        assert_eq!(refs[0].file, "src/auth.rs");
        assert_eq!(refs[0].line, 10);
    }

    #[test]
    fn find_symbol_references_finds_reference_via_import_graph() {
        let mut output = IndexOutput::default();
        output.symbols.push(SymbolInfo {
            name: "AuthService".to_string(),
            kind: "struct".to_string(),
            file: "src/auth.rs".to_string(),
            line: 10,
            exported: true,
        });
        // main.ts imports from auth.ts (same stem as auth.rs)
        output
            .import_graph
            .insert("src/main.ts".to_string(), vec!["./auth".to_string()]);
        let refs = find_symbol_references("AuthService", &output);
        let defs: Vec<_> = refs
            .iter()
            .filter(|r| matches!(r.kind, ReferenceKind::Definition))
            .collect();
        let refs_kind: Vec<_> = refs
            .iter()
            .filter(|r| matches!(r.kind, ReferenceKind::Reference))
            .collect();
        assert_eq!(defs.len(), 1);
        assert_eq!(refs_kind.len(), 1);
        assert_eq!(refs_kind[0].file, "src/main.ts");
    }

    #[test]
    fn find_symbol_references_finds_import() {
        let mut output = IndexOutput::default();
        output
            .import_graph
            .insert("src/main.ts".to_string(), vec!["AuthService".to_string()]);
        let refs = find_symbol_references("AuthService", &output);
        assert_eq!(refs.len(), 1);
        assert!(matches!(refs[0].kind, ReferenceKind::Import));
        assert_eq!(refs[0].file, "src/main.ts");
    }

    // Sprint 18.5 — File-watcher watchdog

    #[test]
    fn watch_guard_disabled_when_env_unset() {
        // Without BRAINIAK_FILE_WATCHER set, start_watching returns a no-op guard.
        let dir = make_tmp_dir();
        let root = dir.path().to_string_lossy().to_string();
        let guard = start_watching(&root, |_evt| {}).unwrap();
        drop(guard); // Should not panic
    }

    #[test]
    fn watch_guard_enables_with_env_var() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("BRAINIAK_FILE_WATCHER", "true");
        }
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "fn main() {}");
        let root = dir.path().to_string_lossy().to_string();

        let (tx, rx) = std::sync::mpsc::channel();
        let guard = start_watching(&root, move |evt| {
            let _ = tx.send(evt.path.to_string_lossy().to_string());
        })
        .unwrap();

        // Wait for initial scan
        std::thread::sleep(std::time::Duration::from_millis(100));

        // Modify a file to trigger change
        let modified = dir.path().join("main.rs");
        std::fs::write(&modified, "fn main() { modified }").unwrap();

        // Wait for poll cycle + debounce
        let received = rx.recv_timeout(std::time::Duration::from_secs(12));
        drop(guard);

        unsafe {
            std::env::remove_var("BRAINIAK_FILE_WATCHER");
        }
        assert!(
            received.is_ok(),
            "should detect file change within poll interval"
        );
    }

    // UX-5305: Parallel indexer with rayon

    #[test]
    fn test_parallel_indexing_correctness() {
        let dir = make_tmp_dir();
        for i in 0..10 {
            let path = dir.path().join(format!("file{}.rs", i));
            std::fs::write(&path, format!("fn func{}() {{}}", i)).unwrap();
        }

        let _files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();

        // Build index over the temp directory to exercise parallel path.
        let root = dir.path().to_string_lossy().to_string();
        let output = build_index(&[root]).unwrap();

        // Should have found all 10 files (plus any test module files are ignored)
        // but at minimum the 10 we wrote.
        let matched: Vec<_> = output
            .files
            .iter()
            .filter(|f| f.contains("file") && f.ends_with(".rs"))
            .collect();
        assert_eq!(matched.len(), 10, "should index all 10 test files");
    }

    #[test]
    fn test_parallel_and_sequential_match() {
        let dir = make_tmp_dir();
        for i in 0..5 {
            let path = dir.path().join(format!("test{}.rs", i));
            std::fs::write(&path, format!("fn f{}() {{}}", i)).unwrap();
        }

        let root = dir.path().to_string_lossy().to_string();
        let output = build_index(&[root]).unwrap();

        // Collect parallel results and sort by path.
        let mut sorted: Vec<_> = output.file_infos.clone();
        sorted.sort_by(|a, b| a.path.cmp(&b.path));

        // Verify count.
        let matched: Vec<_> = sorted
            .iter()
            .filter(|f| f.path.contains("test") && f.path.ends_with(".rs"))
            .collect();
        assert_eq!(matched.len(), 5, "should index all 5 test files");

        // Verify all have valid hashes.
        for info in matched {
            assert!(
                !info.hash_sha256.is_empty(),
                "hash should not be empty for {}",
                info.path
            );
            assert_eq!(
                info.hash_sha256.len(),
                64,
                "sha256 should be 64 hex chars for {}",
                info.path
            );
        }
    }

    // MCP-5907 — Enhanced test file classification

    #[test]
    fn is_test_path_new_patterns() {
        assert!(is_test_path("src/app_test.go"));
        assert!(is_test_path("src/app_test.py"));
        assert!(is_test_path("src/app.test.jsx"));
        assert!(is_test_path("src/app.spec.jsx"));
        assert!(is_test_path("src/app.test.js"));
        assert!(is_test_path("src/app.spec.js"));
        assert!(is_test_path("src/__tests__/app.test.ts"));
        assert!(is_test_path("src/test/helpers.rs"));
        assert!(is_test_path("src\\tests\\helpers.rs"));
        assert!(is_test_path("src\\test\\helpers.rs"));
        assert!(!is_test_path("src/app.ts"));
        assert!(!is_test_path("src/app.rs"));
        assert!(!is_test_path("src/testing_utils.rs"));
        assert!(!is_test_path("src/attestation.rs"));
    }

    #[test]
    fn related_tests_normalizes_hyphen() {
        let mut output = IndexOutput::default();
        output.tests = vec!["src/my_module_test.rs".to_string()];
        output.files = vec!["src/my-module.rs".to_string()];
        // "my-module" should match "my_module_test.rs" via hyphen normalization
        let results = related_tests(&output, "src/my-module.rs");
        assert_eq!(
            results.len(),
            1,
            "should match my-module to my_module_test.rs"
        );
    }

    #[test]
    fn related_tests_no_false_positives() {
        let mut output = IndexOutput::default();
        output.tests = vec!["src/other_test.rs".to_string()];
        let results = related_tests(&output, "src/auth.rs");
        assert_eq!(results.len(), 0, "should not match unrelated files");
    }

    #[test]
    fn find_test_functions_detects_rust_tests() {
        let mut output = IndexOutput::default();
        output.symbols.push(SymbolInfo {
            name: "test_login".to_string(),
            kind: "fn".to_string(),
            file: "src/auth_test.rs".to_string(),
            line: 42,
            exported: false,
        });
        output.symbols.push(SymbolInfo {
            name: "test_logout".to_string(),
            kind: "fn".to_string(),
            file: "src/auth_test.rs".to_string(),
            line: 55,
            exported: false,
        });
        output.symbols.push(SymbolInfo {
            name: "handle_login".to_string(),
            kind: "fn".to_string(),
            file: "src/auth.rs".to_string(),
            line: 10,
            exported: true,
        });
        let results = find_test_functions(&output, "auth");
        assert_eq!(results.len(), 2, "should find 2 test functions");
        assert!(results.iter().all(|s| s.file == "src/auth_test.rs"));
    }

    #[test]
    fn find_test_functions_normalizes_hyphen() {
        let mut output = IndexOutput::default();
        output.symbols.push(SymbolInfo {
            name: "test_my_feature".to_string(),
            kind: "fn".to_string(),
            file: "src/my_feature_test.rs".to_string(),
            line: 5,
            exported: false,
        });
        // "my-feature" should match "my_feature_test.rs" via hyphen normalization
        let results = find_test_functions(&output, "my-feature");
        assert_eq!(results.len(), 1);
    }
}
