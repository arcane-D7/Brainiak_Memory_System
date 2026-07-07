//! Brainiak MCP — Search and retrieval tools.
//!
//! This module contains the MCP tools related to searching the workspace:
//!   - `search_workspace`    – BM25-ranked file and symbol search
//!   - `find_symbol`         – Locate symbol definitions
//!   - `find_file_by_intent` – Natural language file search
//!
//! Future additions (get_related_tests, search_workspace_memory, etc.) may be
//! moved here from `lib.rs` as part of the ongoing modularization effort.

use crate::utils::project_root_prefix;
use crate::{get_str_param, utils};
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::{
    FileMatch, IndexOutput, find_files_by_intent, find_symbol as indexer_find_symbol,
    find_test_functions, related_tests,
};
use brainiak_search::{Doc as SearchDoc, bm25_rank as search_bm25};
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// BM25 Cache (reactivated — PERF-6015)
// ---------------------------------------------------------------------------

/// Cached BM25 corpus for a workspace with TTL-based expiration.
struct Bm25CacheEntry {
    /// Pre-built search documents for BM25 ranking.
    all_docs: Vec<SearchDoc>,
    /// doc_id → kind mapping ("file" or "symbol")
    doc_kinds: HashMap<String, &'static str>,
    /// When this cache was built.
    built_at: Instant,
}

impl Bm25CacheEntry {
    fn is_stale(&self) -> bool {
        self.built_at.elapsed() > Duration::from_secs(300) // 5 min TTL
    }
}

static BM25_CACHE: OnceLock<RwLock<HashMap<String, Bm25CacheEntry>>> = OnceLock::new();

fn bm25_cache() -> &'static RwLock<HashMap<String, Bm25CacheEntry>> {
    BM25_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Invalidate the BM25 cache for a workspace (called when index changes).
///
/// Since the cache key includes index hash and kinds, we remove all entries
/// that start with the workspace_id prefix.
pub fn invalidate_bm25_cache(workspace_id: &str) {
    if let Ok(mut write) = bm25_cache().write() {
        let prefix = format!("{}|", workspace_id);
        write.retain(|key, _| !key.starts_with(&prefix));
    }
}

/// Build a cache key that includes workspace_id, index signature, and kinds.
/// This prevents stale cache hits when tests run in parallel with the same
/// workspace_id but different index data, or when kinds filter changes.
fn bm25_cache_key(
    workspace_id: &str,
    index: &IndexOutput,
    root_prefix: Option<&str>,
    kinds: &[String],
) -> String {
    // Include index signature: file count, symbol count, and a hash of file paths
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::Hasher;
    for f in &index.files {
        hasher.write(f.as_bytes());
        hasher.write_u8(0);
    }
    for s in &index.symbols {
        hasher.write(s.name.as_bytes());
        hasher.write_u8(0);
        hasher.write(s.file.as_bytes());
        hasher.write_u8(0);
    }
    let index_hash = hasher.finish();
    let kinds_sig = {
        let mut sorted: Vec<&String> = kinds.iter().collect();
        sorted.sort();
        sorted
            .iter()
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "{}|{}|{}|{}",
        workspace_id,
        index_hash,
        root_prefix.unwrap_or(""),
        kinds_sig
    )
}

/// Get or build the BM25 cache for a workspace.
fn get_or_build_bm25(
    workspace_id: &str,
    index: &IndexOutput,
    root_prefix: Option<&str>,
    kinds: &[String],
) -> Bm25CacheEntry {
    let cache_key = bm25_cache_key(workspace_id, index, root_prefix, kinds);

    // Try read lock (fast path)
    if let Ok(read) = bm25_cache().read()
        && let Some(entry) = read.get(&cache_key)
        && !entry.is_stale()
    {
        return Bm25CacheEntry {
            all_docs: entry.all_docs.clone(),
            doc_kinds: entry.doc_kinds.clone(),
            built_at: entry.built_at,
        };
    }

    // Build new cache (slow path)
    let mut all_docs: Vec<SearchDoc> = Vec::new();
    let mut doc_kinds: HashMap<String, &'static str> = HashMap::new();

    if kinds.contains(&"file".to_string()) {
        for f in &index.files {
            if root_prefix.as_ref().is_none_or(|rp| f.starts_with(rp)) {
                let id = format!("file:{}", f);
                doc_kinds.insert(id.clone(), "file");
                all_docs.push(SearchDoc::new(&id, f));
            }
        }
    }
    if kinds.contains(&"symbol".to_string()) {
        for s in &index.symbols {
            if root_prefix.as_ref().is_none_or(|rp| s.file.starts_with(rp)) {
                let id = format!("symbol:{}::{}", s.file, s.name);
                doc_kinds.insert(id.clone(), "symbol");
                let text = format!("{} {} {}", s.name, s.kind, s.file);
                all_docs.push(SearchDoc::new(&id, &text));
            }
        }
    }

    let entry = Bm25CacheEntry {
        all_docs,
        doc_kinds,
        built_at: Instant::now(),
    };

    // Write to cache
    if let Ok(mut write) = bm25_cache().write() {
        write.insert(
            cache_key,
            Bm25CacheEntry {
                all_docs: entry.all_docs.clone(),
                doc_kinds: entry.doc_kinds.clone(),
                built_at: entry.built_at,
            },
        );
    }

    entry
}

/// Extract a match preview (snippet + line number) from a file for a given
/// search term. Returns `(snippet, line_number)` or `(null, null)` if the
/// file cannot be read or the term is not found.
fn extract_match_preview(file_path: &str, search_term: &str) -> (Option<String>, Option<usize>) {
    if search_term.is_empty() {
        return (None, None);
    }
    let content = match std::fs::read_to_string(file_path) {
        Ok(c) => c,
        Err(_) => return (None, None),
    };
    let term_lower = search_term.to_lowercase();
    for (idx, line) in content.lines().enumerate() {
        if line.to_lowercase().contains(&term_lower) {
            let preview: String = line.trim().chars().take(120).collect();
            return (Some(preview), Some(idx + 1));
        }
    }
    (None, None)
}

/// `search_workspace` – BM25-ranked search across files and symbols.
///
/// Supports `kinds` filter (file/symbol) and `limit` pagination.
/// The query is tokenized using the search crate's tokenizer so that
/// stop-words and short tokens are handled consistently.
pub async fn search_workspace(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let query_raw = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(10) as usize;
    let kinds: Vec<String> = request
        .args
        .get("kinds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_else(|| vec!["file".to_string(), "symbol".to_string()]);
    let root_prefix = resolved_project_id.and_then(|pid| utils::project_root_prefix(db_path, pid));

    let start = std::time::Instant::now();

    // Use cached BM25 corpus (with TTL) instead of rebuilding every call
    let cache_entry =
        get_or_build_bm25(&request.workspace_id, index, root_prefix.as_deref(), &kinds);
    let all_docs = cache_entry.all_docs;
    let doc_id_to_kind = cache_entry.doc_kinds;

    let ranked = if query_raw.is_empty() {
        Vec::new()
    } else {
        search_bm25(query_raw, &all_docs)
    };

    let total_found = ranked.len();
    let results_truncated = total_found > limit;
    let elapsed_ms = start.elapsed().as_millis();

    let mut results: Vec<serde_json::Value> = Vec::new();
    for (doc_id, score) in ranked.iter().take(limit) {
        match doc_id_to_kind.get(doc_id).copied() {
            Some("file") => {
                let path = doc_id.strip_prefix("file:").unwrap_or(doc_id);
                let (match_preview, line) = extract_match_preview(path, query_raw);
                results.push(serde_json::json!({
                    "kind": "file",
                    "path": path,
                    "score": score,
                    "match_preview": match_preview,
                    "line": line,
                }));
            }
            Some("symbol") => {
                let without_prefix = doc_id.strip_prefix("symbol:").unwrap_or(doc_id);
                let parts: Vec<&str> = without_prefix.splitn(2, "::").collect();
                if parts.len() == 2 {
                    let (match_preview, line) = extract_match_preview(parts[0], parts[1]);
                    results.push(serde_json::json!({
                        "kind": "symbol",
                        "file": parts[0],
                        "name": parts[1],
                        "score": score,
                        "match_preview": match_preview,
                        "line": line,
                    }));
                }
            }
            _ => {}
        }
    }

    let total = results.len();
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "results": results,
            "total": total,
            "query": query_raw,
            "elapsed_ms": elapsed_ms,
            "results_truncated": results_truncated,
            "project_id": resolved_project_id,
            "search_method": "bm25",
        }),
    })
}

/// `find_symbol` – Locate where a symbol is defined in the workspace index.
///
/// Results are filtered by `project_id` when available.
/// Uses O(1) hash lookup via `symbol_index` when populated.
pub fn find_symbol_tool(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let symbol = get_str_param(request, "symbol")?;

    // O(1) hash lookup via symbol_index when populated
    let matches = if !index.symbol_index.is_empty() {
        let key = symbol.to_lowercase();
        index
            .symbol_index
            .get(&key)
            .map(|indices| {
                indices
                    .iter()
                    .filter_map(|&i| index.symbols.get(i))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    } else {
        // Fall back to linear scan
        indexer_find_symbol(index, symbol)
    };

    let filtered: Vec<_> = if let Some(pid) = resolved_project_id {
        let root_prefix = project_root_prefix(db_path, pid);
        matches
            .into_iter()
            .filter(|m| root_prefix.as_ref().is_none_or(|rp| m.file.starts_with(rp)))
            .collect()
    } else {
        matches
    };
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "matches": filtered,
            "project_id": resolved_project_id,
        }),
    })
}

/// `find_file_by_intent` – Natural language file search.
///
/// Uses the indexer intent-matching heuristic with an optional `limit`.
pub fn find_file_by_intent_tool(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let intent = crate::get_str_param_aliases(request, "query", &["intent"])?;
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(8) as usize;
    let files = find_files_by_intent(index, intent, limit);
    let filtered: Vec<FileMatch> = if let Some(pid) = resolved_project_id {
        let root_prefix = project_root_prefix(db_path, pid);
        files
            .into_iter()
            .filter(|f| root_prefix.as_ref().is_none_or(|rp| f.path.starts_with(rp)))
            .collect()
    } else {
        files
    };

    let total = filtered.len();
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "ok": true,
            "query": intent,
            "results": filtered,
            "total": total,
            "project_id": resolved_project_id,
        }),
    })
}

/// `get_related_tests` – Returns test files and test functions related to a
/// given source file or module name.
///
/// Searches the index for:
/// 1. Test file paths (via `related_tests`) that contain the target stem
/// 2. Test functions (symbols starting with `test_` or ending with `_test`)
///    whose file paths contain the target
///
/// Target normalization: `-` is replaced with `_` so that `my-module` matches
/// `my_module_test.rs`.
pub fn get_related_tests_tool(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let target = crate::get_str_param_aliases(request, "file_path", &["target"])?;
    let mut tests = related_tests(index, target);
    if let Some(pid) = resolved_project_id {
        let root_prefix = project_root_prefix(db_path, pid);
        tests.retain(|t| root_prefix.as_ref().is_none_or(|rp| t.starts_with(rp)));
    }
    let test_functions = find_test_functions(index, target);
    let test_fn_info: Vec<serde_json::Value> = test_functions
        .iter()
        .map(|s| {
            serde_json::json!({
                "name": s.name,
                "file": s.file,
                "line": s.line,
            })
        })
        .collect();
    let heuristic = "name_similarity_and_import_graph";
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "tests": tests,
            "test_file_count": tests.len(),
            "test_functions": test_fn_info,
            "test_function_count": test_fn_info.len(),
            "total_tests": test_fn_info.len(),
            "project_id": resolved_project_id,
            "search_method": "hybrid",
            "heuristic": heuristic,
            "matched_by": "file_name_stem_and_symbol_prefix_suffix_match",
        }),
    })
}

/// `find_symbol_references` — Deterministic symbol navigation using the
/// import graph and symbol table (SCIP/LSIF-style).
///
/// Replaces fuzzy string matching with exact symbol + import graph lookup.
pub fn find_symbol_references_tool(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let symbol = get_str_param(request, "symbol")?;
    let refs = brainiak_indexer::find_symbol_references(symbol, index);
    let filtered: Vec<_> = if let Some(pid) = resolved_project_id {
        let root_prefix = project_root_prefix(db_path, pid);
        refs.into_iter()
            .filter(|r| root_prefix.as_ref().is_none_or(|rp| r.file.starts_with(rp)))
            .collect()
    } else {
        refs
    };
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "symbol": symbol,
            "references": filtered,
            "project_id": resolved_project_id,
            "search_method": "import_graph",
        }),
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;
    use brainiak_indexer::{IndexOutput, SymbolInfo};
    use std::sync::Arc;

    fn make_request(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test-workspace".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test-req-id".to_string(),
        }
    }

    fn empty_index() -> Arc<IndexOutput> {
        Arc::new(IndexOutput::default())
    }

    fn index_with_file(path: &str) -> Arc<IndexOutput> {
        Arc::new(IndexOutput {
            files: vec![path.to_string()],
            file_infos: vec![],
            symbols: vec![],
            import_graph: HashMap::new(),
            tests: vec![],
            file_embeddings: HashMap::new(),
            symbol_embeddings: HashMap::new(),
            symbol_index: HashMap::new(),
        })
    }

    fn index_with_symbols(symbols: Vec<SymbolInfo>) -> Arc<IndexOutput> {
        let mut symbol_index: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, sym) in symbols.iter().enumerate() {
            let key = sym.name.to_lowercase();
            symbol_index.entry(key).or_default().push(i);
        }
        Arc::new(IndexOutput {
            files: vec![],
            file_infos: vec![],
            symbols,
            import_graph: HashMap::new(),
            tests: vec![],
            file_embeddings: HashMap::new(),
            symbol_embeddings: HashMap::new(),
            symbol_index,
        })
    }

    // ── search_workspace ────────────────────────────────────────────────

    #[test]
    fn test_search_workspace_missing_query() {
        let request = make_request("search_workspace", serde_json::json!({}));
        let index = empty_index();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(search_workspace(&request, &index, None, "test.db"));
        let response = result.unwrap();
        // Missing query returns empty results but ok=true (query_raw defaults to "")
        assert!(response.ok);
        assert_eq!(response.output["results"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn test_search_workspace_empty_index() {
        let request = make_request(
            "search_workspace",
            serde_json::json!({"query": "something"}),
        );
        let index = empty_index();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(search_workspace(&request, &index, None, "test.db"));
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["results"].as_array().unwrap().len(), 0);
    }

    // ── find_symbol ─────────────────────────────────────────────────────

    #[test]
    fn test_find_symbol_missing_name() {
        let request = make_request("find_symbol", serde_json::json!({}));
        let index = empty_index();
        let result = find_symbol_tool(&request, &index, None, "test.db");
        let response = result.unwrap_err();
        let err_string = response.to_string();
        assert!(err_string.contains("missing") || err_string.contains("parameter"));
    }

    #[test]
    fn test_find_symbol_not_found() {
        let request = make_request("find_symbol", serde_json::json!({"symbol": "NonExistent"}));
        let index = empty_index();
        let result = find_symbol_tool(&request, &index, None, "test.db").unwrap();
        assert!(result.ok);
        assert_eq!(result.output["matches"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn test_find_symbol_uses_hash_index() {
        // Populate an index with a symbol and its symbol_index
        let symbols = vec![SymbolInfo {
            name: "MyFunction".to_string(),
            kind: "fn".to_string(),
            file: "src/lib.rs".to_string(),
            line: 10,
            exported: true,
        }];
        let index = index_with_symbols(symbols);

        let request = make_request("find_symbol", serde_json::json!({"symbol": "myfunction"}));
        let result = find_symbol_tool(&request, &index, None, "test.db").unwrap();
        assert!(result.ok);
        let matches = result.output["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["name"], "MyFunction");
    }

    // ── find_file_by_intent ─────────────────────────────────────────────

    #[test]
    fn test_find_file_by_intent_missing_query() {
        let request = make_request("find_file_by_intent", serde_json::json!({}));
        let index = empty_index();
        let result = find_file_by_intent_tool(&request, &index, None, "test.db");
        let response = result.unwrap_err();
        let err_string = response.to_string();
        assert!(err_string.contains("intent") || err_string.contains("missing"));
    }

    #[test]
    fn test_find_file_by_intent_no_results() {
        let request = make_request(
            "find_file_by_intent",
            serde_json::json!({"intent": "nonexistent_file_xyz"}),
        );
        let index = index_with_file("src/main.rs");
        let result = find_file_by_intent_tool(&request, &index, None, "test.db").unwrap();
        assert!(result.ok);
        assert_eq!(result.output["results"].as_array().unwrap().len(), 0);
    }

    // ── get_related_tests ───────────────────────────────────────────────

    #[test]
    fn test_get_related_tests_missing_symbol() {
        let request = make_request("get_related_tests", serde_json::json!({}));
        let index = empty_index();
        let result = get_related_tests_tool(&request, &index, None, "test.db");
        let response = result.unwrap_err();
        let err_string = response.to_string();
        assert!(err_string.contains("target") || err_string.contains("missing"));
    }

    #[test]
    fn test_get_related_tests_no_tests() {
        let request = make_request(
            "get_related_tests",
            serde_json::json!({"target": "MyStruct"}),
        );
        let index = empty_index();
        let result = get_related_tests_tool(&request, &index, None, "test.db").unwrap();
        assert!(result.ok);
        assert_eq!(result.output["tests"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn test_get_related_tests_with_results() {
        let symbols = vec![
            SymbolInfo {
                name: "test_login".to_string(),
                kind: "fn".to_string(),
                file: "src/auth_test.rs".to_string(),
                line: 42,
                exported: false,
            },
            SymbolInfo {
                name: "test_logout".to_string(),
                kind: "fn".to_string(),
                file: "src/auth_test.rs".to_string(),
                line: 55,
                exported: false,
            },
        ];
        let mut index = IndexOutput::default();
        index.tests = vec![
            "src/auth_test.rs".to_string(),
            "src/auth_helper_test.rs".to_string(),
        ];
        index.symbols = symbols;
        // Build symbol_index
        for (i, sym) in index.symbols.iter().enumerate() {
            let key = sym.name.to_lowercase();
            index.symbol_index.entry(key).or_default().push(i);
        }

        let request = make_request(
            "get_related_tests",
            serde_json::json!({"target": "auth.rs"}),
        );
        let index_arc = Arc::new(index);
        let result = get_related_tests_tool(&request, &index_arc, None, "test.db").unwrap();
        assert!(result.ok);
        assert_eq!(result.output["tests"].as_array().unwrap().len(), 2);
        assert_eq!(result.output["test_file_count"].as_u64().unwrap(), 2);
        assert_eq!(result.output["test_function_count"].as_u64().unwrap(), 2);
        let functions = result.output["test_functions"].as_array().unwrap();
        assert_eq!(functions.len(), 2);
        assert_eq!(functions[0]["name"], "test_login");
        assert_eq!(functions[1]["name"], "test_logout");
    }

    // ── find_symbol_references ──────────────────────────────────────────

    #[test]
    fn test_find_symbol_references_missing_name() {
        let request = make_request("find_symbol_references", serde_json::json!({}));
        let index = empty_index();
        let result = find_symbol_references_tool(&request, &index, None, "test.db");
        let response = result.unwrap_err();
        let err_string = response.to_string();
        assert!(err_string.contains("symbol") || err_string.contains("missing"));
    }

    #[test]
    fn test_find_symbol_references_no_results() {
        let request = make_request(
            "find_symbol_references",
            serde_json::json!({"symbol": "NonExistent"}),
        );
        let index = empty_index();
        let result = find_symbol_references_tool(&request, &index, None, "test.db").unwrap();
        assert!(result.ok);
        assert_eq!(result.output["references"].as_array().unwrap().len(), 0);
    }
}
