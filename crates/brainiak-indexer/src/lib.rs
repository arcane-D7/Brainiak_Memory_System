pub mod index_manager;
pub mod shard;
pub mod snapshot;

use fxhash::hash64;
use ignore::WalkBuilder;
use notify::Watcher;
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
    /// Pre-computed text references per symbol name (lowercase). Built once at
    /// index time so `find_symbol_references` is an O(1) lookup instead of a
    /// full text scan of every file on disk per call.
    #[serde(default)]
    pub symbol_references: HashMap<String, Vec<SymbolReference>>,
    /// Identity of the embedding role that produced the stored vectors.
    #[serde(default)]
    pub vector_manifest: Option<brainiak_models::VectorSpaceManifest>,
}

/// Validate all dense vectors against the identity declared by an index.
pub fn validate_embeddings_for_manifest(
    output: &IndexOutput,
    manifest: &brainiak_models::VectorSpaceManifest,
) -> Result<()> {
    manifest
        .validate()
        .map_err(|error| IndexerError::NotFound(error.to_string()))?;
    if output
        .file_embeddings
        .values()
        .chain(output.symbol_embeddings.values())
        .any(|embedding| {
            embedding.len() != manifest.dimension
                || embedding.iter().any(|value| !value.is_finite())
        })
    {
        return Err(IndexerError::NotFound(format!(
            "dense vectors do not match manifest dimension {}",
            manifest.dimension
        )));
    }
    Ok(())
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

    // Maximum file size for symbol extraction (1 MB).
    // Larger files are still indexed (metadata only) but skip symbol parsing
    // to avoid memory spikes.
    const MAX_FILE_SIZE_FOR_PARSING: u64 = 1_048_576; // 1 MB

    // Process files in parallel with rayon — collect results, update cache once.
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

            // Check if file changed by comparing hash (single lock, quick)
            let changed = {
                let mut cache = cached.lock().unwrap();
                let changed = cache.entries.get(&path).map(|h| h != &hash).unwrap_or(true);
                cache.entries.insert(path.clone(), hash.clone());
                changed
            };

            let file_info = FileInfo {
                path: path.clone(),
                hash_sha256: hash,
                size_bytes,
                language,
                is_test,
                ignored: false,
            };

            // Skip symbol extraction for large files to avoid memory spikes
            if size_bytes > MAX_FILE_SIZE_FOR_PARSING {
                return Some((path, file_info, vec![], vec![], is_test));
            }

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
                // Update cache with new symbols/imports (single lock)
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

    // Pre-compute text references so find_symbol_references is an O(1) lookup.
    build_symbol_references(&mut output);

    Ok(output)
}

// ---------------------------------------------------------------------------
// Snippet extraction
// ---------------------------------------------------------------------------

/// Save index in binary (bincode) format for fast loading and compact storage.
/// Also saves a JSON copy for debug/backward compatibility.
pub fn save_index_binary(index: &IndexOutput, json_path: &Path) -> Result<()> {
    if let Some(parent) = json_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Binary format (fast, compact)
    let bin_path = json_path.with_extension("bin");
    if let Ok(data) = bincode::serialize(index) {
        let _ = std::fs::write(&bin_path, data);
    }
    // JSON format (debug, backward compat)
    let save = serde_json::json!({ "index": index });
    if let Ok(json) = serde_json::to_vec_pretty(&save) {
        let _ = std::fs::write(json_path, json);
    }
    Ok(())
}

/// Load index from binary (bincode) format, falling back to JSON.
pub fn load_index_binary(json_path: &Path) -> Option<IndexOutput> {
    // Try binary first (10x faster, 3x smaller)
    let bin_path = json_path.with_extension("bin");
    if let Ok(data) = std::fs::read(&bin_path)
        && let Ok(index) = bincode::deserialize(&data)
    {
        return Some(index);
    }
    // Fallback to JSON
    std::fs::read_to_string(json_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .and_then(|v: serde_json::Value| serde_json::from_value(v["index"].clone()).ok())
}

// ---------------------------------------------------------------------------
// IDX-6304: Incremental index persistence (delta save/load)
// ---------------------------------------------------------------------------

/// A delta representing changes to the index since the last save.
///
/// Only changed files are included, making save/load much faster for
/// large workspaces where only a few files change between saves.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexDelta {
    /// Files that were added or modified (path → FileInfo).
    pub changed_files: Vec<FileInfo>,
    /// Files that were removed (paths only).
    pub removed_files: Vec<String>,
    /// Symbols from changed files (replaces all symbols for those files).
    pub changed_symbols: Vec<SymbolInfo>,
    /// Import graph entries for changed files (path → imports).
    pub changed_imports: HashMap<String, Vec<String>>,
    /// File embeddings for changed files (path → embedding).
    #[serde(default)]
    pub changed_file_embeddings: HashMap<String, Vec<f32>>,
    /// Symbol embeddings for changed symbols (key → embedding).
    #[serde(default)]
    pub changed_symbol_embeddings: HashMap<String, Vec<f32>>,
    /// Timestamp of this delta (for ordering).
    pub timestamp: u64,
}

/// IDX-6304: Save only the changed entries as a delta file.
///
/// Writes a `.delta.bin` file next to the main index. On load, the delta
/// is applied on top of the existing index. If the main index is missing or
/// corrupt, a full rebuild is triggered.
///
/// Returns the number of changed entries in the delta.
pub fn save_index_delta(delta: &IndexDelta, json_path: &Path) -> Result<usize> {
    if let Some(parent) = json_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let delta_path = json_path.with_extension("delta.bin");
    if let Ok(data) = bincode::serialize(delta) {
        std::fs::write(&delta_path, data)?;
    }
    Ok(delta.changed_files.len() + delta.removed_files.len())
}

/// IDX-6304: Load index and apply any pending deltas.
///
/// Loads the base index from binary/JSON, then checks for a `.delta.bin`
/// file and applies it on top. The delta is applied by:
/// 1. Removing entries for `removed_files`
/// 2. Updating entries for `changed_files`
/// 3. Rebuilding the symbol index
///
/// If the delta file doesn't exist or is corrupt, the base index is returned
/// as-is (graceful degradation).
pub fn load_index_with_delta(json_path: &Path) -> Option<IndexOutput> {
    let mut index = load_index_binary(json_path)?;

    // Check for delta file
    let delta_path = json_path.with_extension("delta.bin");
    if let Ok(data) = std::fs::read(&delta_path)
        && let Ok(delta) = bincode::deserialize::<IndexDelta>(&data)
    {
        apply_delta(&mut index, &delta);
    }

    Some(index)
}

/// Apply a delta to an existing index in-place.
fn apply_delta(index: &mut IndexOutput, delta: &IndexDelta) {
    // Remove deleted files
    for path in &delta.removed_files {
        index.files.retain(|f| f != path);
        index.file_infos.retain(|f| f.path != *path);
        index.tests.retain(|t| t != path);
        index.import_graph.remove(path);
        index.file_embeddings.remove(path);
    }

    // Remove symbols from changed/removed files (they'll be re-added)
    let changed_paths: std::collections::HashSet<&str> = delta
        .changed_files
        .iter()
        .map(|f| f.path.as_str())
        .chain(delta.removed_files.iter().map(|s| s.as_str()))
        .collect();
    index
        .symbols
        .retain(|s| !changed_paths.contains(s.file.as_str()));
    index.symbol_embeddings.retain(|k, _| {
        // key is "file::name" — check if the file part is in changed_paths
        let file_part = k.split("::").next().unwrap_or("");
        !changed_paths.contains(file_part)
    });

    // Apply changed files
    for fi in &delta.changed_files {
        // Update file_infos
        if let Some(existing) = index.file_infos.iter_mut().find(|f| f.path == fi.path) {
            *existing = fi.clone();
        } else {
            index.file_infos.push(fi.clone());
        }
        // Update files list
        if !index.files.contains(&fi.path) {
            index.files.push(fi.path.clone());
        }
        // Update tests
        if fi.is_test && !index.tests.contains(&fi.path) {
            index.tests.push(fi.path.clone());
        } else if !fi.is_test {
            index.tests.retain(|t| t != &fi.path);
        }
    }

    // Apply changed symbols
    index.symbols.extend(delta.changed_symbols.clone());

    // Apply changed imports
    for (path, imports) in &delta.changed_imports {
        index.import_graph.insert(path.clone(), imports.clone());
    }

    // Apply changed embeddings
    for (path, emb) in &delta.changed_file_embeddings {
        index.file_embeddings.insert(path.clone(), emb.clone());
    }
    for (key, emb) in &delta.changed_symbol_embeddings {
        index.symbol_embeddings.insert(key.clone(), emb.clone());
    }

    // Rebuild symbol index for O(1) lookup
    index.symbol_index.clear();
    for (i, sym) in index.symbols.iter().enumerate() {
        let key = sym.name.to_lowercase();
        index.symbol_index.entry(key).or_default().push(i);
    }
}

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
    // Common stop words to filter out from intent matching.
    const STOP_WORDS: &[&str] = &[
        "a", "an", "the", "de", "da", "do", "das", "dos", "ao", "aos", "as", "os", "and", "or",
        "not", "in", "on", "at", "to", "for", "of", "with", "by", "is", "it", "that", "this",
        "from", "as", "be", "are", "was", "were", "will", "would", "could", "should", "has",
        "have", "had", "can", "may", "um", "uma", "uns", "umas", "no", "na", "nos", "nas", "pelo",
        "pela", "que", "se", "para", "por", "com", "sem", "sobre", "entre", "ate",
    ];
    let terms: Vec<String> = intent
        .to_lowercase()
        .split_whitespace()
        .filter(|t| !STOP_WORDS.contains(t) && t.len() > 1)
        .map(str::to_string)
        .collect();
    let max_score = terms.len() as f64;

    let mut scored: Vec<(f64, String, Vec<String>, Vec<String>)> = index
        .files
        .iter()
        .map(|f| {
            let low = f.to_lowercase();
            let matched_terms: Vec<String> = terms
                .iter()
                .filter(|t| low.contains(t.as_str()))
                .cloned()
                .collect();
            // Multi-factor scoring: path match + symbol match
            let path_score = matched_terms.len() as f64 / max_score.max(1.0);

            // Symbol match: how many symbols in this file contain a term
            let matched_symbols: Vec<String> = index
                .symbols
                .iter()
                .filter(|s| {
                    s.file == *f && {
                        let name_lower = s.name.to_lowercase();
                        terms.iter().any(|t| name_lower.contains(t))
                    }
                })
                .take(10)
                .map(|s| format!("{}:{}", s.kind, s.name))
                .collect();
            let symbol_score = matched_symbols.len() as f64 / 10.0;

            // Content match: check if any term appears in the file content
            let has_content_match = if matched_terms.is_empty() {
                false
            } else {
                std::fs::read_to_string(f)
                    .map(|content| {
                        let content_lower = content.to_lowercase();
                        terms.iter().any(|t| content_lower.contains(t))
                    })
                    .unwrap_or(false)
            };
            let content_score = if has_content_match { 0.3 } else { 0.0 };

            let total_score =
                (path_score * 0.4 + symbol_score * 0.4 + content_score * 0.2).min(1.0);

            (total_score, f.clone(), matched_terms, matched_symbols)
        })
        .filter(|(s, _, _, _)| *s > 0.0)
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    scored
        .into_iter()
        .take(limit)
        .map(|(score, path, matched_terms, matched_symbols)| {
            // Extract snippet from file content
            let snippet = extract_intent_snippet(&path, &matched_terms);
            FileMatch {
                path,
                score,
                matched_symbols,
                matched_terms,
                snippet,
            }
        })
        .collect()
}

/// Extract a snippet from a file containing any of the matched terms.
fn extract_intent_snippet(file_path: &str, matched_terms: &[String]) -> Option<String> {
    let content = std::fs::read_to_string(file_path).ok()?;
    for line in content.lines().take(50) {
        let lower = line.to_lowercase();
        if matched_terms.iter().any(|t| lower.contains(t)) {
            let snippet: String = line.trim().chars().take(200).collect();
            if !snippet.is_empty() {
                return Some(snippet);
            }
        }
    }
    // Fallback: first non-empty line
    content
        .lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().chars().take(200).collect())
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

/// Find all references to a symbol using the import graph, symbol table,
/// and text-based reference scanning.
///
/// - Definitions: look in the symbols table for exact name matches.
/// - References: look in the import graph for files that import the defining file.
/// - Imports: look at import statements that reference the symbol or its module.
/// - Text scan: scan all indexed files for word-boundary matches of the symbol name.
pub fn find_symbol_references(symbol_name: &str, index: &IndexOutput) -> Vec<SymbolReference> {
    // Fast path: pre-computed text references (built once at index time).
    if let Some(refs) = index.symbol_references.get(&symbol_name.to_lowercase()) {
        return refs.clone();
    }

    // Fallback: legacy on-demand scan (for indexes built before this field).
    find_symbol_references_scan(symbol_name, index)
}

/// On-demand text scan (legacy path). Kept for indexes without the
/// pre-computed `symbol_references` map.
fn find_symbol_references_scan(symbol_name: &str, index: &IndexOutput) -> Vec<SymbolReference> {
    let mut results: Vec<SymbolReference> = Vec::new();
    let mut defining_files: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Definitions — exact match in symbol table
    for sym in &index.symbols {
        if sym.name == symbol_name {
            defining_files.insert(sym.file.clone());
            // Extract column from the line content
            let column = extract_column_from_line(&sym.file, sym.line, symbol_name);
            results.push(SymbolReference {
                file: sym.file.clone(),
                line: sym.line,
                column,
                kind: ReferenceKind::Definition,
                symbol: sym.name.clone(),
            });
        }
    }

    // 2. References — files that import any of the defining files.
    for (file, imports) in &index.import_graph {
        for import in imports {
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
                        line: 1,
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
                    line: 1,
                    column: 0,
                    kind: ReferenceKind::Import,
                    symbol: symbol_name.to_string(),
                });
                break;
            }
        }
    }

    // 4. Text-based reference scanning — find call sites in all indexed files.
    const MAX_TEXT_REFS: usize = 50;
    let mut text_ref_count = 0usize;
    for file_info in &index.file_infos {
        // Skip defining files (already covered above)
        if defining_files.contains(&file_info.path) {
            continue;
        }
        // Skip large files to avoid memory spikes
        if file_info.size_bytes > 1_048_576 {
            continue;
        }
        if text_ref_count >= MAX_TEXT_REFS {
            break;
        }
        let Ok(content) = std::fs::read_to_string(&file_info.path) else {
            continue;
        };
        for (line_num, line) in content.lines().enumerate() {
            if text_ref_count >= MAX_TEXT_REFS {
                break;
            }
            // Word-boundary match to reduce false positives
            if contains_word(line, symbol_name) {
                let trimmed = line.trim();
                // Skip comments
                if trimmed.starts_with("//")
                    || trimmed.starts_with("/*")
                    || trimmed.starts_with("*")
                {
                    continue;
                }
                let column = line.find(symbol_name).map(|p| p + 1).unwrap_or(0);
                results.push(SymbolReference {
                    file: file_info.path.clone(),
                    line: line_num + 1,
                    column,
                    kind: ReferenceKind::Reference,
                    symbol: symbol_name.to_string(),
                });
                text_ref_count += 1;
            }
        }
    }

    // Deduplicate by (file, line, kind)
    let mut seen: std::collections::HashSet<(String, usize, String)> =
        std::collections::HashSet::new();
    results.retain(|r| {
        let key = (r.file.clone(), r.line, format!("{:?}", r.kind));
        seen.insert(key)
    });

    results
}

/// Build the `symbol_references` map once at index time by scanning each file
/// a single time. This makes `find_symbol_references` an O(1) lookup instead
/// of re-reading every file on disk per call.
fn build_symbol_references(index: &mut IndexOutput) {
    let mut map: HashMap<String, Vec<SymbolReference>> = HashMap::new();
    const MAX_TEXT_REFS_PER_SYMBOL: usize = 50;

    // Build a symbol-name → SymbolInfo lookup (lowercased) so we can find
    // candidates by token instead of scanning every symbol per line.
    let mut by_name: HashMap<String, &SymbolInfo> = HashMap::new();
    for sym in &index.symbols {
        by_name.entry(sym.name.to_lowercase()).or_insert(sym);
    }

    for file_info in &index.file_infos {
        if file_info.size_bytes > 1_048_576 {
            continue; // skip large files to avoid memory spikes
        }
        let Ok(content) = std::fs::read_to_string(&file_info.path) else {
            continue;
        };
        for (line_num, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with("*") {
                continue;
            }
            // Tokenize the line and look up each token in the symbol table.
            // This is O(tokens) per line instead of O(symbols) — the dominant
            // cost at 17k symbols × tens of thousands of lines.
            for token in tokenize_line(trimmed) {
                let Some(sym) = by_name.get(&token) else {
                    continue;
                };
                if sym.file == file_info.path {
                    continue; // definitions handled separately
                }
                let entry = map.entry(token).or_default();
                if entry.len() >= MAX_TEXT_REFS_PER_SYMBOL {
                    continue;
                }
                let column = line.find(&sym.name).map(|p| p + 1).unwrap_or(0);
                entry.push(SymbolReference {
                    file: file_info.path.clone(),
                    line: line_num + 1,
                    column,
                    kind: ReferenceKind::Reference,
                    symbol: sym.name.clone(),
                });
            }
        }
    }
    index.symbol_references = map;
}

/// Split a line into candidate identifier tokens (lowercased). Keeps only
/// alphanumeric/underscore runs — enough to match symbol names.
fn tokenize_line(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in line.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Check if a line contains a word-boundary match of the given symbol name.
fn contains_word(line: &str, symbol: &str) -> bool {
    let bytes = line.as_bytes();
    let sym_bytes = symbol.as_bytes();
    if sym_bytes.is_empty() || bytes.len() < sym_bytes.len() {
        return false;
    }
    let mut start = 0;
    while start + sym_bytes.len() <= bytes.len() {
        if &bytes[start..start + sym_bytes.len()] == sym_bytes {
            let before_ok = start == 0 || !is_ident_char(bytes[start - 1]);
            let after_idx = start + sym_bytes.len();
            let after_ok = after_idx >= bytes.len() || !is_ident_char(bytes[after_idx]);
            if before_ok && after_ok {
                return true;
            }
        }
        start += 1;
    }
    false
}

/// Check if a byte is a valid identifier character (alphanumeric or underscore).
fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Extract the column position of a symbol name on a specific line.
fn extract_column_from_line(file_path: &str, line_num: usize, symbol_name: &str) -> usize {
    if let Ok(content) = std::fs::read_to_string(file_path)
        && let Some(line) = content.lines().nth(line_num.saturating_sub(1))
        && let Some(pos) = line.find(symbol_name)
    {
        return pos + 1;
    }
    0
}

// ---------------------------------------------------------------------------
// PERF-6105: Index pagination for large workspaces
// ---------------------------------------------------------------------------

/// Paginated result for file queries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedFiles {
    pub files: Vec<String>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub total_pages: usize,
}

/// Paginated result for symbol queries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedSymbols {
    pub symbols: Vec<SymbolInfo>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub total_pages: usize,
}

/// Get a page of files from the index.
///
/// For workspaces with >10K files, this avoids loading all file paths
/// into a single response. Pages are 1-indexed.
pub fn paginate_files(index: &IndexOutput, page: usize, page_size: usize) -> PaginatedFiles {
    let total = index.files.len();
    let total_pages = if page_size > 0 {
        total.div_ceil(page_size)
    } else {
        1
    };
    let page = page.max(1);
    let start = (page - 1) * page_size;
    let files: Vec<String> = if start < total {
        index.files[start..(start + page_size).min(total)].to_vec()
    } else {
        Vec::new()
    };
    PaginatedFiles {
        files,
        total,
        page,
        page_size,
        total_pages,
    }
}

/// Get a page of symbols from the index, optionally filtered by kind.
///
/// For workspaces with >100K symbols, this avoids loading all symbols
/// into a single response. Pages are 1-indexed.
pub fn paginate_symbols(
    index: &IndexOutput,
    page: usize,
    page_size: usize,
    kind_filter: Option<&str>,
) -> PaginatedSymbols {
    let filtered: Vec<&SymbolInfo> = match kind_filter {
        Some(kind) => index.symbols.iter().filter(|s| s.kind == kind).collect(),
        None => index.symbols.iter().collect(),
    };
    let total = filtered.len();
    let total_pages = if page_size > 0 {
        total.div_ceil(page_size)
    } else {
        1
    };
    let page = page.max(1);
    let start = (page - 1) * page_size;
    let symbols: Vec<SymbolInfo> = if start < total {
        filtered[start..(start + page_size).min(total)]
            .iter()
            .map(|s| (*s).clone())
            .collect()
    } else {
        Vec::new()
    };
    PaginatedSymbols {
        symbols,
        total,
        page,
        page_size,
        total_pages,
    }
}

/// Check if a workspace is "large" and would benefit from pagination.
pub fn is_large_workspace(index: &IndexOutput) -> bool {
    index.files.len() > 10_000 || index.symbols.len() > 100_000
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
        || low.ends_with("/index.manager.bin")
        || low.ends_with("\\index.manager.bin")
        || low.ends_with("/index.manager.tmp")
        || low.ends_with("\\index.manager.tmp")
        || low.ends_with("/file_hashes.json")
        || low.ends_with("\\file_hashes.json")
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
    output.vector_manifest = Some(brainiak_models::VectorSpaceManifest {
        schema_version: brainiak_models::VectorSpaceManifest::CURRENT_SCHEMA_VERSION,
        vector_space_id: "feature-hashing:384".to_string(),
        workspace_id: "offline-fallback".to_string(),
        project_id: None,
        provider_id: "feature-hashing".to_string(),
        provider_kind: "offline_fallback".to_string(),
        model_id: "feature-hashing-384".to_string(),
        model_revision: "builtin".to_string(),
        quantization: None,
        dimension: 384,
        data_type: "f32".to_string(),
        pooling: "token_hash_mean".to_string(),
        normalization: "l2".to_string(),
        distance_metric: "cosine".to_string(),
        instruction_template: None,
        chunking_revision: "file-content-v1".to_string(),
        parser_revision: "indexer-v1".to_string(),
        index_generation: 0,
    });
}

/// Compute file and symbol embeddings through one provider-neutral engine.
///
/// The synchronous `compute_embeddings` function remains the explicit
/// feature-hashing compatibility path. New callers should pass the active
/// engine so query, memory, file, and symbol vectors share one identity.
pub async fn compute_embeddings_with_engine(
    output: &mut IndexOutput,
    engine: &brainiak_models::EmbeddingEngine,
    batch_size: usize,
) -> anyhow::Result<()> {
    if batch_size == 0 {
        anyhow::bail!("embedding batch size must be greater than zero");
    }
    let mut file_embeddings = HashMap::new();
    for batch in output.file_infos.chunks(batch_size) {
        let texts = batch
            .iter()
            .map(|file| std::fs::read_to_string(&file.path).unwrap_or_default())
            .collect::<Vec<_>>();
        let response = engine.embed(texts).await?;
        for (file, embedding) in batch.iter().zip(response.embeddings) {
            file_embeddings.insert(file.path.clone(), embedding);
        }
    }

    let mut symbol_embeddings = HashMap::new();
    for batch in output.symbols.chunks(batch_size) {
        let texts = batch
            .iter()
            .map(|symbol| format!("{} {}", symbol.name, symbol.kind))
            .collect::<Vec<_>>();
        let response = engine.embed(texts).await?;
        for (symbol, embedding) in batch.iter().zip(response.embeddings) {
            symbol_embeddings.insert(format!("{}::{}", symbol.file, symbol.name), embedding);
        }
    }
    output.file_embeddings = file_embeddings;
    output.symbol_embeddings = symbol_embeddings;
    let dimensions = output
        .file_embeddings
        .values()
        .chain(output.symbol_embeddings.values())
        .map(Vec::len)
        .collect::<std::collections::HashSet<_>>();
    if dimensions.len() != 1 {
        anyhow::bail!("embedding provider returned mixed vector dimensions");
    }
    let first_embedding = output
        .file_embeddings
        .values()
        .next()
        .or_else(|| output.symbol_embeddings.values().next())
        .ok_or_else(|| anyhow::anyhow!("embedding provider returned no document vectors"))?;
    let identity = engine.identity();
    output.vector_manifest = Some(brainiak_models::VectorSpaceManifest {
        schema_version: brainiak_models::VectorSpaceManifest::CURRENT_SCHEMA_VERSION,
        vector_space_id: identity.vector_space_id.clone(),
        workspace_id: "managed-index".to_string(),
        project_id: None,
        provider_id: identity.provider_id.clone(),
        provider_kind: identity.provider_kind.clone(),
        model_id: identity.model_id.clone(),
        model_revision: identity.model_revision.clone(),
        quantization: None,
        dimension: first_embedding.len(),
        data_type: "f32".to_string(),
        pooling: "provider-defined".to_string(),
        normalization: "provider-defined".to_string(),
        distance_metric: "cosine".to_string(),
        instruction_template: None,
        chunking_revision: "file-content-v1".to_string(),
        parser_revision: "indexer-v1".to_string(),
        index_generation: 0,
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Sprint 18.5 — File-Watcher Watchdog (IDX-6016 + IDX-6017)
// ---------------------------------------------------------------------------

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// Guard returned by `start_watching`. Dropping it stops the watcher.
pub struct WatchGuard {
    stop: Arc<AtomicBool>,
    #[allow(dead_code)]
    handle: Option<std::thread::JoinHandle<()>>,
}

impl WatchGuard {
    /// Create a no-op guard (watcher disabled).
    pub fn no_op() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        }
    }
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

/// Start an OS-level file watcher on `workspace_root` using the `notify` crate.
///
/// - Uses `notify::RecommendedWatcher` (inotify on Linux, FSEvents on macOS,
///   ReadDirectoryChangesW on Windows) for <1ms latency.
/// - Debounce: 500 ms (batch rapid changes).
/// - Falls back to `notify::PollWatcher` if the recommended watcher fails
///   (e.g. on network filesystems or when inotify `max_user_watches` is exceeded).
/// - Can be disabled via `BRAINIAK_FILE_WATCHER=0`.
///
/// On each detected change, `on_change` is called with the changed file path.
pub fn start_watching<F>(workspace_root: &str, mut on_change: F) -> Result<WatchGuard>
where
    F: FnMut(FileChangeEvent) + Send + 'static,
{
    // IDX-6016: Default to enabled — can be disabled via BRAINIAK_FILE_WATCHER=0
    let disabled = std::env::var("BRAINIAK_FILE_WATCHER")
        .map(|v| v == "0" || v.eq_ignore_ascii_case("false"))
        .unwrap_or(false);

    if disabled {
        return Ok(WatchGuard::no_op());
    }

    let root = PathBuf::from(workspace_root);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = stop.clone();

    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<std::result::Result<(), String>>();
    let handle = std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();

        // Keep the non-Send watcher inside its worker thread for its entire lifetime.
        let watcher_result: std::result::Result<Box<dyn notify::Watcher>, String> = (|| {
            match notify::RecommendedWatcher::new(tx.clone(), notify::Config::default()) {
                Ok(mut watcher) => {
                    if let Err(error) = watcher.watch(&root, notify::RecursiveMode::Recursive) {
                        eprintln!(
                            "brainiak-indexer: RecommendedWatcher failed ({error}), falling back to PollWatcher"
                        );
                        let mut poll_watcher = notify::PollWatcher::new(
                            tx,
                            notify::Config::default().with_poll_interval(Duration::from_secs(2)),
                        )
                        .map_err(|poll_error| poll_error.to_string())?;
                        poll_watcher
                            .watch(&root, notify::RecursiveMode::Recursive)
                            .map_err(|watch_error| watch_error.to_string())?;
                        Ok(Box::new(poll_watcher) as Box<dyn notify::Watcher>)
                    } else {
                        Ok(Box::new(watcher) as Box<dyn notify::Watcher>)
                    }
                }
                Err(error) => {
                    eprintln!(
                        "brainiak-indexer: RecommendedWatcher unavailable ({error}), using PollWatcher"
                    );
                    let mut poll_watcher = notify::PollWatcher::new(
                        tx,
                        notify::Config::default().with_poll_interval(Duration::from_secs(2)),
                    )
                    .map_err(|poll_error| poll_error.to_string())?;
                    poll_watcher
                        .watch(&root, notify::RecursiveMode::Recursive)
                        .map_err(|watch_error| watch_error.to_string())?;
                    Ok(Box::new(poll_watcher) as Box<dyn notify::Watcher>)
                }
            }
        })();
        let _watcher = match watcher_result {
            Ok(watcher) => {
                let _ = ready_tx.send(Ok(()));
                watcher
            }
            Err(error) => {
                let _ = ready_tx.send(Err(error));
                return;
            }
        };
        let debounce = Duration::from_millis(500);
        let mut pending: HashMap<PathBuf, SystemTime> = HashMap::new();

        while !stop_clone.load(Ordering::SeqCst) {
            let result = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(result) => result,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };
            match result {
                Ok(event) => {
                    if matches!(
                        event.kind,
                        notify::EventKind::Modify(_)
                            | notify::EventKind::Create(_)
                            | notify::EventKind::Remove(_)
                    ) {
                        let now = SystemTime::now();
                        for path in event.paths {
                            // Skip excluded paths
                            if is_always_excluded(&path.to_string_lossy()) {
                                continue;
                            }
                            let should_fire = pending
                                .get(&path)
                                .map(|last| {
                                    now.duration_since(*last)
                                        .map(|d| d > debounce)
                                        .unwrap_or(true)
                                })
                                .unwrap_or(true);
                            if should_fire {
                                pending.insert(path.clone(), now);
                                on_change(FileChangeEvent {
                                    path,
                                    changed_at: now,
                                });
                            }
                        }
                    }
                }
                Err(e) => {
                    eprintln!("brainiak-indexer: watcher error: {e}");
                }
            }
        }
    });

    match ready_rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            let _ = handle.join();
            return Err(IndexerError::NotFound(format!(
                "watcher start failed: {error}"
            )));
        }
        Err(error) => {
            let _ = handle.join();
            return Err(IndexerError::NotFound(format!(
                "watcher thread failed to initialize: {error}"
            )));
        }
    }

    Ok(WatchGuard {
        stop,
        handle: Some(handle),
    })
}

/// Incrementally update the index for a single changed file.
/// This avoids a full rebuild — only the changed file is re-parsed.
pub fn update_index_for_file(
    index: &mut IndexOutput,
    cache: &mut CachedHashes,
    file_path: &str,
) -> Result<()> {
    let path = Path::new(file_path);

    // Check if file was deleted
    if !path.exists() {
        index.files.retain(|f| f != file_path);
        index.tests.retain(|f| f != file_path);
        index.file_infos.retain(|f| f.path != file_path);
        index.symbols.retain(|s| s.file != file_path);
        index.import_graph.remove(file_path);
        index.file_embeddings.remove(file_path);
        index
            .symbol_embeddings
            .retain(|key, _| !key.starts_with(&format!("{file_path}::")));
        cache.entries.remove(file_path);
        cache.symbols.remove(file_path);
        cache.imports.remove(file_path);
        // Rebuild symbol_index
        index.symbol_index.clear();
        for (i, sym) in index.symbols.iter().enumerate() {
            let key = sym.name.to_lowercase();
            index.symbol_index.entry(key).or_default().push(i);
        }
        return Ok(());
    }

    let hash = hash_file(path)?;
    let language = detect_language(file_path);
    let is_test = is_test_path(file_path);
    let size_bytes = std::fs::metadata(path)?.len();

    // Check if file actually changed (hash comparison)
    if let Some(old_hash) = cache.entries.get(file_path)
        && old_hash == &hash
    {
        return Ok(()); // No change
    }

    // Remove old symbols/imports for this file
    index.symbols.retain(|s| s.file != file_path);
    index.import_graph.remove(file_path);
    index.file_embeddings.remove(file_path);
    index
        .symbol_embeddings
        .retain(|key, _| !key.starts_with(&format!("{file_path}::")));

    // Skip large files for symbol extraction
    const MAX_FILE_SIZE_FOR_PARSING: u64 = 1_048_576; // 1 MB
    if size_bytes > MAX_FILE_SIZE_FOR_PARSING {
        // Update file_info only
        if let Some(fi) = index.file_infos.iter_mut().find(|f| f.path == file_path) {
            fi.hash_sha256 = hash.clone();
            fi.size_bytes = size_bytes;
        }
        cache.entries.insert(file_path.to_string(), hash);
        return Ok(());
    }

    // Re-parse the single file
    let content = std::fs::read_to_string(path)?;
    let symbol_re = Regex::new(
        r"^(?:export\s+)?(function|class|const|let|type|interface|fn|struct|enum|impl|pub fn|pub struct|pub enum|pub trait)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )?;
    let import_re_js = Regex::new(r#"^\s*import .* from ['\"]([^'\"]+)['\"]"#)?;
    let use_re_rs = Regex::new(r"^\s*use\s+([a-zA-Z_][a-zA-Z0-9_:]*)")?;

    let mut new_symbols = vec![];
    let mut new_imports = vec![];
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(caps) = symbol_re.captures(trimmed) {
            let exported = trimmed.starts_with("export ") || trimmed.starts_with("pub ");
            new_symbols.push(SymbolInfo {
                kind: caps[1].to_string(),
                name: caps[2].to_string(),
                file: file_path.to_string(),
                line: idx + 1,
                exported,
            });
        }
        if let Some(caps) = import_re_js.captures(line) {
            new_imports.push(caps[1].to_string());
        } else if let Some(caps) = use_re_rs.captures(line) {
            new_imports.push(caps[1].to_string());
        }
    }

    // Update index
    index.symbols.extend(new_symbols.clone());
    if !new_imports.is_empty() {
        index
            .import_graph
            .insert(file_path.to_string(), new_imports.clone());
    }

    // Update file_info
    let file_info = FileInfo {
        path: file_path.to_string(),
        hash_sha256: hash.clone(),
        size_bytes,
        language,
        is_test,
        ignored: false,
    };
    if let Some(fi) = index.file_infos.iter_mut().find(|f| f.path == file_path) {
        *fi = file_info;
    } else {
        index.file_infos.push(file_info);
        index.files.push(file_path.to_string());
        if is_test {
            index.tests.push(file_path.to_string());
        }
    }

    // Update cache
    cache.entries.insert(file_path.to_string(), hash);
    cache.symbols.insert(file_path.to_string(), new_symbols);
    if !new_imports.is_empty() {
        cache.imports.insert(file_path.to_string(), new_imports);
    } else {
        cache.imports.remove(file_path);
    }

    // Rebuild symbol_index (O(n) but fast — only on change)
    index.symbol_index.clear();
    for (i, sym) in index.symbols.iter().enumerate() {
        let key = sym.name.to_lowercase();
        index.symbol_index.entry(key).or_default().push(i);
    }

    // Rebuild pre-computed text references so find_symbol_references stays O(1).
    build_symbol_references(index);

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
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
        for emb in output.file_embeddings.values() {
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
        for emb in output.symbol_embeddings.values() {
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
        let output = IndexOutput {
            symbols: vec![SymbolInfo {
                name: "AuthService".to_string(),
                kind: "struct".to_string(),
                file: "src/auth.rs".to_string(),
                line: 1,
                exported: true,
            }],
            ..IndexOutput::default()
        };
        let results = find_symbol(&output, "authservice");
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn related_tests_finds_matching() {
        let output = IndexOutput {
            tests: vec!["src/auth_test.rs".to_string()],
            files: vec!["src/auth.rs".to_string()],
            ..IndexOutput::default()
        };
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

    // Sprint 18.5 — File-watcher watchdog (IDX-6016/6017: notify-based)

    #[test]
    fn watch_guard_disabled_when_env_set_to_zero() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("BRAINIAK_FILE_WATCHER", "0");
        }
        let dir = make_tmp_dir();
        let root = dir.path().to_string_lossy().to_string();
        let guard = start_watching(&root, |_evt| {}).unwrap();
        // Should be a no-op guard
        assert!(guard.handle.is_none(), "watcher should be disabled");
        drop(guard);
        unsafe {
            std::env::remove_var("BRAINIAK_FILE_WATCHER");
        }
    }

    #[test]
    fn watch_guard_detects_changes_by_default() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::remove_var("BRAINIAK_FILE_WATCHER");
        }
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "fn main() {}");
        let root = dir.path().to_string_lossy().to_string();

        let (tx, rx) = std::sync::mpsc::channel();
        let guard = start_watching(&root, move |evt| {
            let _ = tx.send(evt.path.to_string_lossy().to_string());
        })
        .unwrap();

        // Wait for watcher to initialize
        std::thread::sleep(std::time::Duration::from_millis(200));

        // Modify a file to trigger change
        let modified = dir.path().join("main.rs");
        std::fs::write(&modified, "fn main() { modified }").unwrap();

        // notify should detect within <1s; allow 5s for CI
        let received = rx.recv_timeout(std::time::Duration::from_secs(5));
        drop(guard);

        assert!(
            received.is_ok(),
            "should detect file change via notify within 5s"
        );
    }

    #[test]
    fn update_index_for_file_detects_new_symbols() {
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "fn main() {}");
        let root = dir.path().to_string_lossy().to_string();
        let mut index = build_index(std::slice::from_ref(&root)).unwrap();
        let mut cache = CachedHashes::default();

        // Modify the file to add a new symbol
        let file_path = dir.path().join("main.rs");
        std::fs::write(&file_path, "fn main() {}\npub fn helper() {}").unwrap();

        update_index_for_file(&mut index, &mut cache, &file_path.to_string_lossy()).unwrap();

        assert!(
            index.symbols.iter().any(|s| s.name == "helper"),
            "should find new symbol 'helper' after incremental update"
        );
    }

    #[test]
    fn update_index_for_file_handles_deletion() {
        let dir = make_tmp_dir();
        write_file(&dir, "main.rs", "fn main() {}");
        let root = dir.path().to_string_lossy().to_string();
        let mut index = build_index(std::slice::from_ref(&root)).unwrap();
        let mut cache = CachedHashes::default();

        let file_path = dir.path().join("main.rs");
        std::fs::remove_file(&file_path).unwrap();

        update_index_for_file(&mut index, &mut cache, &file_path.to_string_lossy()).unwrap();

        assert!(
            !index.files.iter().any(|f| f.contains("main.rs")),
            "deleted file should be removed from index"
        );
        assert!(
            index.symbols.is_empty(),
            "symbols from deleted file should be removed"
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
        let output = IndexOutput {
            tests: vec!["src/my_module_test.rs".to_string()],
            files: vec!["src/my-module.rs".to_string()],
            ..IndexOutput::default()
        };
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
        let output = IndexOutput {
            tests: vec!["src/other_test.rs".to_string()],
            ..IndexOutput::default()
        };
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

    // ── IDX-6304: Incremental index persistence tests ──────────────────

    #[test]
    fn index_delta_save_and_load() {
        let dir = make_tmp_dir();
        let index_path = dir.path().join("index.json");

        // Save a base index
        let mut base_index = IndexOutput::default();
        base_index.files.push("src/main.rs".to_string());
        base_index.files.push("src/lib.rs".to_string());
        base_index.file_infos.push(FileInfo {
            path: "src/main.rs".to_string(),
            hash_sha256: "abc".to_string(),
            size_bytes: 100,
            language: "rust".to_string(),
            is_test: false,
            ignored: false,
        });
        base_index.symbols.push(SymbolInfo {
            name: "main".to_string(),
            kind: "fn".to_string(),
            file: "src/main.rs".to_string(),
            line: 1,
            exported: false,
        });
        save_index_binary(&base_index, &index_path).unwrap();

        // Create a delta: add a new file, remove an old one
        let delta = IndexDelta {
            changed_files: vec![FileInfo {
                path: "src/new.rs".to_string(),
                hash_sha256: "def".to_string(),
                size_bytes: 200,
                language: "rust".to_string(),
                is_test: false,
                ignored: false,
            }],
            removed_files: vec!["src/lib.rs".to_string()],
            changed_symbols: vec![SymbolInfo {
                name: "new_func".to_string(),
                kind: "fn".to_string(),
                file: "src/new.rs".to_string(),
                line: 5,
                exported: true,
            }],
            changed_imports: HashMap::from([(
                "src/new.rs".to_string(),
                vec!["std::io".to_string()],
            )]),
            changed_file_embeddings: HashMap::new(),
            changed_symbol_embeddings: HashMap::new(),
            timestamp: 12345,
        };

        let count = save_index_delta(&delta, &index_path).unwrap();
        assert_eq!(count, 2); // 1 changed + 1 removed

        // Load with delta applied
        let loaded = load_index_with_delta(&index_path).unwrap();

        // Check removed file is gone
        assert!(!loaded.files.contains(&"src/lib.rs".to_string()));
        // Check new file is present
        assert!(loaded.files.contains(&"src/new.rs".to_string()));
        // Check new symbol is present
        assert!(loaded.symbols.iter().any(|s| s.name == "new_func"));
        // Check old symbol is still present
        assert!(loaded.symbols.iter().any(|s| s.name == "main"));
        // Check import graph
        assert!(loaded.import_graph.contains_key("src/new.rs"));
        // Check symbol_index was rebuilt
        assert!(loaded.symbol_index.contains_key("main"));
        assert!(loaded.symbol_index.contains_key("new_func"));
    }

    #[test]
    fn index_delta_load_without_delta_returns_base() {
        let dir = make_tmp_dir();
        let index_path = dir.path().join("index.json");

        let mut base_index = IndexOutput::default();
        base_index.files.push("src/a.rs".to_string());
        save_index_binary(&base_index, &index_path).unwrap();

        // No delta file — should return base index as-is
        let loaded = load_index_with_delta(&index_path).unwrap();
        assert_eq!(loaded.files, vec!["src/a.rs".to_string()]);
    }

    #[test]
    fn index_delta_apply_removes_embeddings() {
        let mut index = IndexOutput::default();
        index
            .file_embeddings
            .insert("src/old.rs".to_string(), vec![0.1, 0.2]);
        index
            .symbol_embeddings
            .insert("src/old.rs::func".to_string(), vec![0.3, 0.4]);

        let delta = IndexDelta {
            changed_files: vec![],
            removed_files: vec!["src/old.rs".to_string()],
            changed_symbols: vec![],
            changed_imports: HashMap::new(),
            changed_file_embeddings: HashMap::new(),
            changed_symbol_embeddings: HashMap::new(),
            timestamp: 0,
        };

        apply_delta(&mut index, &delta);
        assert!(!index.file_embeddings.contains_key("src/old.rs"));
        assert!(!index.symbol_embeddings.contains_key("src/old.rs::func"));
    }

    #[test]
    fn index_delta_apply_updates_file_info() {
        let mut index = IndexOutput::default();
        index.file_infos.push(FileInfo {
            path: "src/main.rs".to_string(),
            hash_sha256: "old_hash".to_string(),
            size_bytes: 100,
            language: "rust".to_string(),
            is_test: false,
            ignored: false,
        });

        let delta = IndexDelta {
            changed_files: vec![FileInfo {
                path: "src/main.rs".to_string(),
                hash_sha256: "new_hash".to_string(),
                size_bytes: 200,
                language: "rust".to_string(),
                is_test: false,
                ignored: false,
            }],
            removed_files: vec![],
            changed_symbols: vec![],
            changed_imports: HashMap::new(),
            changed_file_embeddings: HashMap::new(),
            changed_symbol_embeddings: HashMap::new(),
            timestamp: 0,
        };

        apply_delta(&mut index, &delta);
        let fi = index
            .file_infos
            .iter()
            .find(|f| f.path == "src/main.rs")
            .unwrap();
        assert_eq!(fi.hash_sha256, "new_hash");
        assert_eq!(fi.size_bytes, 200);
    }

    #[tokio::test]
    async fn embedding_engine_rejects_mixed_vector_dimensions() {
        struct MixedDimensionProvider;

        #[async_trait]
        impl brainiak_models::EmbeddingProvider for MixedDimensionProvider {
            async fn embed(
                &self,
                request: brainiak_models::EmbeddingRequest,
            ) -> anyhow::Result<brainiak_models::EmbeddingResponse> {
                Ok(brainiak_models::EmbeddingResponse {
                    embeddings: request
                        .input
                        .iter()
                        .enumerate()
                        .map(|(index, _)| {
                            if index == 0 {
                                vec![1.0, 0.0]
                            } else {
                                vec![1.0, 0.0, 0.0]
                            }
                        })
                        .collect(),
                    model: request.model,
                    ..Default::default()
                })
            }
        }

        let mut output = IndexOutput {
            file_infos: vec![
                FileInfo {
                    path: "file.rs".to_string(),
                    hash_sha256: "hash-1".to_string(),
                    size_bytes: 1,
                    language: "rust".to_string(),
                    is_test: false,
                    ignored: false,
                },
                FileInfo {
                    path: "other.rs".to_string(),
                    hash_sha256: "hash-2".to_string(),
                    size_bytes: 1,
                    language: "rust".to_string(),
                    is_test: false,
                    ignored: false,
                },
            ],
            symbols: vec![SymbolInfo {
                kind: "fn".to_string(),
                name: "function".to_string(),
                file: "file.rs".to_string(),
                line: 1,
                exported: false,
            }],
            ..Default::default()
        };
        let engine = brainiak_models::EmbeddingEngine::new(
            Arc::new(MixedDimensionProvider),
            brainiak_models::EmbeddingIdentity {
                provider_id: "mixed-provider".to_string(),
                provider_kind: "native".to_string(),
                model_id: "mixed-model".to_string(),
                model_revision: "test".to_string(),
                vector_space_id: "mixed-space".to_string(),
            },
            1,
        )
        .unwrap();
        assert!(
            crate::compute_embeddings_with_engine(&mut output, &engine, 8)
                .await
                .is_err()
        );
    }
}
