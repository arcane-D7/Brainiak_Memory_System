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
    IndexOutput, find_files_by_intent, find_symbol as indexer_find_symbol, related_tests,
};
use brainiak_search::{Doc as SearchDoc, bm25_rank as search_bm25};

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

    // Build unified document list for BM25
    let mut all_docs: Vec<SearchDoc> = Vec::new();
    let mut doc_id_to_kind: std::collections::HashMap<String, &'static str> =
        std::collections::HashMap::new();

    if kinds.contains(&"file".to_string()) {
        for f in &index.files {
            if root_prefix.as_ref().is_none_or(|rp| f.starts_with(rp)) {
                let id = format!("file:{}", f);
                doc_id_to_kind.insert(id.clone(), "file");
                all_docs.push(SearchDoc::new(&id, f));
            }
        }
    }
    if kinds.contains(&"symbol".to_string()) {
        for s in &index.symbols {
            if root_prefix.as_ref().is_none_or(|rp| s.file.starts_with(rp)) {
                let id = format!("symbol:{}::{}", s.file, s.name);
                doc_id_to_kind.insert(id.clone(), "symbol");
                let text = format!("{} {} {}", s.name, s.kind, s.file);
                all_docs.push(SearchDoc::new(&id, &text));
            }
        }
    }

    let ranked = if query_raw.is_empty() {
        Vec::new()
    } else {
        search_bm25(query_raw, &all_docs)
    };

    let mut results: Vec<serde_json::Value> = Vec::new();
    for (doc_id, score) in ranked.iter().take(limit) {
        match doc_id_to_kind.get(doc_id).copied() {
            Some("file") => {
                let path = doc_id.strip_prefix("file:").unwrap_or(doc_id);
                results.push(serde_json::json!({
                    "kind": "file",
                    "path": path,
                    "score": score,
                }));
            }
            Some("symbol") => {
                let without_prefix = doc_id.strip_prefix("symbol:").unwrap_or(doc_id);
                let parts: Vec<&str> = without_prefix.splitn(2, "::").collect();
                if parts.len() == 2 {
                    results.push(serde_json::json!({
                        "kind": "symbol",
                        "file": parts[0],
                        "name": parts[1],
                        "score": score,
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
            "project_id": resolved_project_id,
            "search_method": "bm25",
        }),
    })
}

/// `find_symbol` – Locate where a symbol is defined in the workspace index.
///
/// Results are filtered by `project_id` when available.
pub fn find_symbol_tool(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let symbol = get_str_param(request, "symbol")?;
    let matches = indexer_find_symbol(index, symbol);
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
    let intent = get_str_param(request, "intent")?;
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(8) as usize;
    let files = find_files_by_intent(index, intent, limit);
    let filtered: Vec<_> = if let Some(pid) = resolved_project_id {
        let root_prefix = project_root_prefix(db_path, pid);
        files
            .into_iter()
            .filter(|f| root_prefix.as_ref().is_none_or(|rp| f.starts_with(rp)))
            .collect()
    } else {
        files
    };
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "files": filtered,
            "project_id": resolved_project_id,
        }),
    })
}

/// `get_related_tests` – Returns test files related to a given source file or module name.
pub fn get_related_tests_tool(
    request: &ToolRequest,
    index: &IndexOutput,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let target = get_str_param(request, "target")?;
    let mut tests = related_tests(index, target);
    if let Some(pid) = resolved_project_id {
        let root_prefix = project_root_prefix(db_path, pid);
        tests.retain(|t| root_prefix.as_ref().is_none_or(|rp| t.starts_with(rp)));
    }
    let heuristic = "name_similarity_and_import_graph";
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "tests": tests,
            "project_id": resolved_project_id,
            "search_method": "hybrid",
            "heuristic": heuristic,
            "matched_by": "symbol_name_prefix_and_suffix_match",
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
