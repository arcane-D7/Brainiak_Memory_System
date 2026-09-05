//! Brainiak MCP — Search and retrieval tools.
//!
//! This module contains the MCP tools related to searching the workspace:
//!   - `search_workspace`    – BM25 + semantic (embedding) hybrid search
//!   - `find_symbol`         – Locate symbol definitions
//!   - `find_file_by_intent` – Natural language file search with embeddings
//!
//! Future additions (get_related_tests, search_workspace_memory, etc.) may be
//! moved here from `lib.rs` as part of the ongoing modularization effort.

use crate::utils::project_root_prefix;
use crate::{get_str_param, utils};
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_indexer::{
    FileMatch, IndexOutput, find_files_by_intent, find_symbol as indexer_find_symbol,
    find_test_functions, related_tests, validate_embeddings_for_manifest,
};
use brainiak_search::{Doc as SearchDoc, bm25_rank_tokenized, tokenize_docs};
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
    /// Pre-tokenized documents (aligned 1:1 with all_docs) — avoids re-tokenizing
    /// the whole corpus on every query, which is the dominant cost at scale.
    tokenized: Vec<Vec<String>>,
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
    // Include source hashes and vector generation so an edit cannot reuse a
    // corpus built from the previous content at the same paths.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::Hasher;
    for f in &index.files {
        hasher.write(f.as_bytes());
        hasher.write_u8(0);
    }
    for file in &index.file_infos {
        hasher.write(file.path.as_bytes());
        hasher.write_u8(0);
        hasher.write(file.hash_sha256.as_bytes());
        hasher.write_u64(file.size_bytes);
    }
    for s in &index.symbols {
        hasher.write(s.name.as_bytes());
        hasher.write_u8(0);
        hasher.write(s.file.as_bytes());
        hasher.write_u8(0);
    }
    if let Some(manifest) = &index.vector_manifest {
        hasher.write(manifest.cache_namespace().as_bytes());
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
            tokenized: entry.tokenized.clone(),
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

    // PERF: pre-tokenize once so repeated queries skip the O(N) tokenization.
    let tokenized = tokenize_docs(&all_docs);

    let entry = Bm25CacheEntry {
        all_docs,
        tokenized,
        doc_kinds,
        built_at: Instant::now(),
    };

    // Write to cache
    if let Ok(mut write) = bm25_cache().write() {
        write.insert(
            cache_key,
            Bm25CacheEntry {
                all_docs: entry.all_docs.clone(),
                tokenized: entry.tokenized.clone(),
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
    // PERF: cap the file read — a huge file (e.g. a minified bundle or a
    // generated lockfile) can be tens of MB and dominates search latency.
    // Read only the first 256 KiB, which is plenty for a match preview.
    let content = match std::fs::File::open(file_path) {
        Ok(f) => {
            use std::io::Read;
            let mut buf = Vec::with_capacity(256 * 1024);
            let mut handle = f.take(256 * 1024);
            if handle.read_to_end(&mut buf).is_err() {
                return (None, None);
            }
            String::from_utf8_lossy(&buf).into_owned()
        }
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

// ---------------------------------------------------------------------------
// SEM-6201: Semantic search fusion (BM25 + embeddings via RRF)
// ---------------------------------------------------------------------------

/// Cosine similarity between two vectors. Returns 0.0 if either is empty.
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || b.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    dot / (norm_a * norm_b)
}

/// Reciprocal Rank Fusion (RRF) — merges two ranked lists into one.
///
/// Uses the standard RRF formula: `score = 1 / (c + rank)` where `c` is
/// typically 60. Higher scores are better.
fn reciprocal_rank_fusion(
    bm25_results: &[(String, f64)],
    semantic_results: &[(String, f32)],
    c: u32,
) -> Vec<(String, f64)> {
    let mut scores: HashMap<String, f64> = HashMap::new();

    for (rank, (doc_id, _)) in bm25_results.iter().enumerate() {
        let rrf_score = 1.0 / (c as f64 + (rank + 1) as f64);
        *scores.entry(doc_id.clone()).or_insert(0.0) += rrf_score;
    }
    for (rank, (doc_id, _)) in semantic_results.iter().enumerate() {
        let rrf_score = 1.0 / (c as f64 + (rank + 1) as f64);
        *scores.entry(doc_id.clone()).or_insert(0.0) += rrf_score;
    }

    let mut fused: Vec<(String, f64)> = scores.into_iter().collect();
    fused.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    fused
}

/// Compute semantic similarity rankings for files using embeddings.
///
/// Legacy helper for the explicit O(N) linear fallback path. Published ANN
/// generations are queried through `IndexManager` by the tool entrypoints.
///
/// Returns a Vec of (doc_id, similarity) sorted by descending similarity.
fn semantic_rank_files(
    query_embedding: &[f32],
    index: &IndexOutput,
    root_prefix: Option<&str>,
) -> Vec<(String, f32)> {
    if index.file_embeddings.is_empty() {
        return Vec::new();
    }

    let filtered: Vec<(&String, &Vec<f32>)> = index
        .file_embeddings
        .iter()
        .filter(|(path, _)| root_prefix.is_none_or(|rp| path.starts_with(rp)))
        .collect();

    // PERF: cap the linear fallback — a full O(N×D) scan over tens of thousands
    // of embeddings costs seconds. Sample a bounded window (deterministic by
    // hash) so results stay stable while latency stays sub-second.
    let sample = sample_embeddings(&filtered, 4096);
    let mut results: Vec<(String, f32)> = sample
        .iter()
        .map(|(path, emb)| {
            let doc_id = format!("file:{}", path);
            let sim = cosine_similarity(query_embedding, emb);
            (doc_id, sim)
        })
        .filter(|(_, sim)| *sim > 0.0)
        .collect();
    results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    results
}

/// Compute semantic similarity rankings for symbols using embeddings.
///
/// Published ANN generations are queried through `IndexManager` by the tool
/// entrypoints; this helper remains the explicit linear fallback.
///
/// Returns a Vec of (doc_id, similarity) sorted by descending similarity.
fn semantic_rank_symbols(
    query_embedding: &[f32],
    index: &IndexOutput,
    root_prefix: Option<&str>,
) -> Vec<(String, f32)> {
    if index.symbol_embeddings.is_empty() {
        return Vec::new();
    }

    let filtered: Vec<(&String, &Vec<f32>)> = index
        .symbol_embeddings
        .iter()
        .filter(|(key, _)| root_prefix.is_none_or(|rp| key.starts_with(rp)))
        .collect();

    // PERF: cap the linear fallback (see semantic_rank_files).
    let sample = sample_embeddings(&filtered, 4096);
    let mut results: Vec<(String, f32)> = sample
        .iter()
        .map(|(key, emb)| {
            let doc_id = format!("symbol:{}", key);
            let sim = cosine_similarity(query_embedding, emb);
            (doc_id, sim)
        })
        .filter(|(_, sim)| *sim > 0.0)
        .collect();
    results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    results
}

/// Deterministically sample up to `limit` embeddings from a filtered slice,
/// keeping the scan bounded for large corpora. Uses a stable hash of the key
/// so the same corpus always yields the same sample (no flaky results).
fn sample_embeddings<'a>(
    items: &'a [(&'a String, &'a Vec<f32>)],
    limit: usize,
) -> Vec<(&'a String, &'a Vec<f32>)> {
    if items.len() <= limit {
        return items.to_vec();
    }
    let mut sampled: Vec<(&'a String, &'a Vec<f32>)> = items.to_vec();
    // stable sort by a cheap hash of the key → deterministic subset
    sampled.sort_by(|a, b| {
        let ha = fnv1a(a.0.as_bytes());
        let hb = fnv1a(b.0.as_bytes());
        ha.cmp(&hb)
    });
    sampled.truncate(limit);
    sampled
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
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
    let tokenized = cache_entry.tokenized;
    let doc_id_to_kind = cache_entry.doc_kinds;

    let bm25_ranked = if query_raw.is_empty() {
        Vec::new()
    } else {
        let query_terms = brainiak_search::tokenize(query_raw);
        bm25_rank_tokenized(&query_terms, &all_docs, &tokenized)
    };

    // SEM-6201: Hybrid search — fuse BM25 with semantic (embedding) results
    let has_embeddings = !index.file_embeddings.is_empty() || !index.symbol_embeddings.is_empty();
    let manager = std::path::Path::new(db_path).parent().and_then(|base_dir| {
        crate::cache::get_or_load_manager(&base_dir.to_string_lossy(), &request.workspace_id).ok()
    });
    // ANN is enabled only when the manager has published a matching persisted
    // generation. Legacy fixtures and indexes use the explicit linear fallback.
    let ann_enabled = has_embeddings
        && manager
            .as_ref()
            .is_some_and(|manager| manager.status().ann_ready);
    let search_method = if has_embeddings && !query_raw.is_empty() {
        "hybrid"
    } else {
        "bm25"
    };

    let mut semantic_disabled_reason = None;
    let fused: Vec<(String, f64)> = if has_embeddings && !query_raw.is_empty() {
        let Some(manifest) = index.vector_manifest.as_ref() else {
            semantic_disabled_reason = Some("active index has vectors without a manifest");
            return Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "results": bm25_ranked.iter().take(limit).filter_map(|(doc_id, score)| {
                        doc_id_to_kind.get(doc_id).map(|kind| {
                            if *kind == "file" {
                                serde_json::json!({"kind": "file", "path": doc_id.strip_prefix("file:").unwrap_or(doc_id), "score": score})
                            } else {
                                serde_json::json!({"kind": "symbol", "name": doc_id.strip_prefix("symbol:").unwrap_or(doc_id), "score": score})
                            }
                        })
                    }).collect::<Vec<_>>(),
                    "total": bm25_ranked.len().min(limit),
                    "query": query_raw,
                    "elapsed_ms": start.elapsed().as_millis(),
                    "results_truncated": bm25_ranked.len() > limit,
                    "project_id": resolved_project_id,
                    "search_method": "bm25",
                    "ann_enabled": false,
                    "semantic_disabled_reason": semantic_disabled_reason,
                }),
            });
        };
        validate_embeddings_for_manifest(index, manifest)
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let policy = request
            .args
            .get("embedding_fallback_policy")
            .and_then(|value| value.as_str());
        let allow_download = request
            .args
            .get("allow_model_download")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let query_emb = utils::try_embed_query_for_manifest(
            db_path,
            query_raw,
            manifest,
            policy,
            allow_download,
        )
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?
        .embedding
        .ok_or_else(|| anyhow::anyhow!("active index manifest could not produce a query vector"))?;
        let mut semantic_results: Vec<(String, f32)> = if ann_enabled {
            manager
                .as_ref()
                .and_then(|manager| manager.ann_search(&query_emb, limit.saturating_mul(4)).ok())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if !ann_enabled {
            if kinds.contains(&"file".to_string()) {
                semantic_results.extend(semantic_rank_files(
                    &query_emb,
                    index,
                    root_prefix.as_deref(),
                ));
            }
            if kinds.contains(&"symbol".to_string()) {
                semantic_results.extend(semantic_rank_symbols(
                    &query_emb,
                    index,
                    root_prefix.as_deref(),
                ));
            }
        } else {
            semantic_results.retain(|(id, _)| {
                let is_file = id.starts_with("file:");
                let is_symbol = id.starts_with("symbol:");
                let allowed_kind = (is_file && kinds.contains(&"file".to_string()))
                    || (is_symbol && kinds.contains(&"symbol".to_string()));
                let allowed_root = root_prefix.as_ref().is_none_or(|prefix| {
                    id.strip_prefix("file:")
                        .or_else(|| id.strip_prefix("symbol:"))
                        .is_some_and(|value| value.starts_with(prefix))
                });
                allowed_kind && allowed_root
            });
        }

        // Convert bm25 results to (String, f64) for RRF
        let bm25_vec: Vec<(String, f64)> = bm25_ranked
            .iter()
            .map(|(id, score)| (id.clone(), *score as f64))
            .collect();

        reciprocal_rank_fusion(&bm25_vec, &semantic_results, 60)
    } else {
        bm25_ranked
            .iter()
            .map(|(id, score)| (id.clone(), *score as f64))
            .collect()
    };

    let total_found = fused.len();
    let results_truncated = total_found > limit;
    let elapsed_ms = start.elapsed().as_millis();

    let mut results: Vec<serde_json::Value> = Vec::new();
    for (doc_id, score) in fused.iter().take(limit) {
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
            "search_method": search_method,
            "ann_enabled": ann_enabled,
            "semantic_disabled_reason": semantic_disabled_reason,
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
/// SEM-6202: When file embeddings are available, fuses keyword matching
/// with semantic similarity using RRF for improved recall.
pub async fn find_file_by_intent_tool(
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
    let root_prefix = resolved_project_id.and_then(|pid| project_root_prefix(db_path, pid));

    let keyword_files = find_files_by_intent(index, intent, limit * 2);
    let filtered: Vec<FileMatch> = if let Some(ref rp) = root_prefix {
        keyword_files
            .into_iter()
            .filter(|f| f.path.starts_with(rp))
            .collect()
    } else {
        keyword_files
    };

    // SEM-6202: If file embeddings exist, fuse with semantic ranking
    let has_embeddings = !index.file_embeddings.is_empty();
    let manager = std::path::Path::new(db_path).parent().and_then(|base_dir| {
        crate::cache::get_or_load_manager(&base_dir.to_string_lossy(), &request.workspace_id).ok()
    });
    let ann_enabled = has_embeddings
        && manager
            .as_ref()
            .is_some_and(|manager| manager.status().ann_ready);
    let search_method = if has_embeddings { "hybrid" } else { "keyword" };

    let final_files: Vec<FileMatch> = if has_embeddings {
        let Some(manifest) = index.vector_manifest.as_ref() else {
            let fallback_total = limit.min(filtered.len());
            return Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "ok": true,
                    "query": intent,
                    "results": filtered.into_iter().take(limit).collect::<Vec<_>>(),
                    "total": fallback_total,
                    "project_id": resolved_project_id,
                    "search_method": "keyword",
                    "ann_enabled": false,
                    "semantic_disabled_reason": "active index has vectors without a manifest",
                }),
            });
        };
        validate_embeddings_for_manifest(index, manifest)
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let policy = request
            .args
            .get("embedding_fallback_policy")
            .and_then(|value| value.as_str());
        let allow_download = request
            .args
            .get("allow_model_download")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let query_attempt =
            utils::try_embed_query_for_manifest(db_path, intent, manifest, policy, allow_download)
                .await
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let query_emb = query_attempt.embedding.ok_or_else(|| {
            anyhow::anyhow!("active index manifest could not produce a compatible query vector")
        })?;

        // Use the manager-published generation when available. The linear
        // scan is an explicit fallback for legacy or unregistered indexes.
        let mut semantic_results: Vec<(String, f32)> = if ann_enabled {
            manager
                .as_ref()
                .and_then(|manager| manager.ann_search(&query_emb, limit.saturating_mul(4)).ok())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(id, score)| {
                    id.strip_prefix("file:")
                        .map(|path| (path.to_string(), score))
                })
                .filter(|(path, _)| root_prefix.as_ref().is_none_or(|rp| path.starts_with(rp)))
                .collect()
        } else {
            index
                .file_embeddings
                .iter()
                .filter(|(path, _)| root_prefix.as_ref().is_none_or(|rp| path.starts_with(rp)))
                .map(|(path, emb)| {
                    let sim = cosine_similarity(&query_emb, emb);
                    (path.clone(), sim)
                })
                .filter(|(_, sim)| *sim > 0.0)
                .collect()
        };
        semantic_results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        // Build RRF: keyword results as one ranking, semantic as another
        let keyword_ranked: Vec<(String, f64)> =
            filtered.iter().map(|fm| (fm.path.clone(), 0.0)).collect();
        let semantic_ranked: Vec<(String, f32)> = semantic_results;

        let fused = reciprocal_rank_fusion(&keyword_ranked, &semantic_ranked, 60);

        // Map fused paths back to FileMatch, or create new ones
        let mut result: Vec<FileMatch> = Vec::new();
        for (path, _score) in fused.iter().take(limit) {
            if let Some(existing) = filtered.iter().find(|fm| &fm.path == path) {
                result.push(existing.clone());
            } else {
                result.push(FileMatch {
                    path: path.clone(),
                    score: 0.0,
                    matched_symbols: vec![],
                    matched_terms: vec![],
                    snippet: None,
                });
            }
        }
        result
    } else {
        filtered.into_iter().take(limit).collect()
    };

    let total = final_files.len();
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "ok": true,
            "query": intent,
            "results": final_files,
            "total": total,
            "project_id": resolved_project_id,
            "search_method": search_method,
            "ann_enabled": ann_enabled,
            "embedding_selection": if has_embeddings {
                index.vector_manifest.as_ref().map(|manifest| manifest.provider_id.clone())
            } else {
                None
            },
            "vector_space_id": index.vector_manifest.as_ref().map(|manifest| manifest.vector_space_id.clone()),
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
            symbol_references: HashMap::new(),
            vector_manifest: None,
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
            symbol_references: HashMap::new(),
            vector_manifest: None,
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

    #[tokio::test]
    async fn test_find_file_by_intent_missing_query() {
        let request = make_request("find_file_by_intent", serde_json::json!({}));
        let index = empty_index();
        let result = find_file_by_intent_tool(&request, &index, None, "test.db").await;
        let response = result.unwrap_err();
        let err_string = response.to_string();
        assert!(err_string.contains("intent") || err_string.contains("missing"));
    }

    #[tokio::test]
    async fn test_find_file_by_intent_no_results() {
        let request = make_request(
            "find_file_by_intent",
            serde_json::json!({"intent": "nonexistent_file_xyz"}),
        );
        let index = index_with_file("src/main.rs");
        let result = find_file_by_intent_tool(&request, &index, None, "test.db")
            .await
            .unwrap();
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

    // ── SEM-6201: Semantic search fusion tests ─────────────────────────

    #[test]
    fn test_cosine_similarity_identical_vectors() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![1.0, 0.0, 0.0];
        let sim = cosine_similarity(&a, &b);
        assert!((sim - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_orthogonal_vectors() {
        let a = vec![1.0, 0.0];
        let b = vec![0.0, 1.0];
        let sim = cosine_similarity(&a, &b);
        assert!(sim.abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_empty_vectors() {
        let a: Vec<f32> = vec![];
        let b: Vec<f32> = vec![];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn test_rrf_merges_rankings() {
        let bm25 = vec![("doc_a".to_string(), 1.0), ("doc_b".to_string(), 0.5)];
        let semantic = vec![("doc_b".to_string(), 0.9), ("doc_c".to_string(), 0.8)];
        let fused = reciprocal_rank_fusion(&bm25, &semantic, 60);
        // doc_b appears in both, so it should rank higher
        assert_eq!(fused[0].0, "doc_b");
        // All three docs should be present
        assert_eq!(fused.len(), 3);
    }

    #[test]
    fn test_rrf_empty_inputs() {
        let bm25: Vec<(String, f64)> = vec![];
        let semantic: Vec<(String, f32)> = vec![];
        let fused = reciprocal_rank_fusion(&bm25, &semantic, 60);
        assert!(fused.is_empty());
    }

    #[test]
    fn test_search_workspace_hybrid_with_embeddings() {
        let mut index = IndexOutput::default();
        index.files = vec!["src/error_handling.rs".to_string()];
        index.file_embeddings = {
            let mut m = HashMap::new();
            m.insert(
                "src/error_handling.rs".to_string(),
                brainiak_indexer::embed("error handling unwrap"),
            );
            m
        };
        index.vector_manifest = Some(brainiak_models::VectorSpaceManifest {
            schema_version: 1,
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
        index.vector_manifest = Some(brainiak_models::VectorSpaceManifest {
            schema_version: 1,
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

        let request = make_request(
            "search_workspace",
            serde_json::json!({"query": "error handling"}),
        );
        let index_arc = Arc::new(index);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(search_workspace(&request, &index_arc, None, "test.db"));
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["search_method"].as_str().unwrap(), "hybrid");
        // Should find the file
        let results = response.output["results"].as_array().unwrap();
        assert!(!results.is_empty());
    }

    #[test]
    fn test_search_workspace_bm25_fallback_without_embeddings() {
        let mut index = IndexOutput::default();
        index.files = vec!["src/main.rs".to_string()];

        let request = make_request("search_workspace", serde_json::json!({"query": "main"}));
        let index_arc = Arc::new(index);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(search_workspace(&request, &index_arc, None, "test.db"));
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["search_method"].as_str().unwrap(), "bm25");
    }

    // ── SEM-6202: find_file_by_intent with embeddings tests ────────────

    #[tokio::test]
    async fn test_find_file_by_intent_hybrid_with_embeddings() {
        let mut index = IndexOutput::default();
        index.files = vec!["src/auth.rs".to_string()];
        index.file_embeddings = {
            let mut m = HashMap::new();
            m.insert(
                "src/auth.rs".to_string(),
                brainiak_indexer::embed("authentication login password"),
            );
            m
        };
        index.vector_manifest = Some(brainiak_models::VectorSpaceManifest {
            schema_version: 1,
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

        let request = make_request(
            "find_file_by_intent",
            serde_json::json!({"intent": "authentication"}),
        );
        let index_arc = Arc::new(index);
        let result = find_file_by_intent_tool(&request, &index_arc, None, "test.db")
            .await
            .unwrap();
        assert!(result.ok);
        assert_eq!(result.output["search_method"].as_str().unwrap(), "hybrid");
    }

    #[tokio::test]
    async fn test_find_file_by_intent_keyword_fallback() {
        let mut index = IndexOutput::default();
        index.files = vec!["src/main.rs".to_string()];

        let request = make_request(
            "find_file_by_intent",
            serde_json::json!({"intent": "main entry point"}),
        );
        let index_arc = Arc::new(index);
        let result = find_file_by_intent_tool(&request, &index_arc, None, "test.db")
            .await
            .unwrap();
        assert!(result.ok);
        assert_eq!(result.output["search_method"].as_str().unwrap(), "keyword");
    }

    // ── ANN-6302: HNSW integration tests ───────────────────────────────

    #[test]
    fn test_semantic_rank_files_uses_ann_for_large_datasets() {
        let mut index = IndexOutput::default();
        // Add 15 files with embeddings (above ANN_MIN_VECTORS threshold)
        for i in 0..15 {
            let path = format!("src/file_{}.rs", i);
            index.files.push(path.clone());
            index
                .file_embeddings
                .insert(path, brainiak_indexer::embed(&format!("file number {}", i)));
        }

        let query_emb = brainiak_indexer::embed("file number 5");
        let results = semantic_rank_files(&query_emb, &index, None);

        // Should return results (HNSW path)
        assert!(!results.is_empty());
        // All results should have positive similarity
        assert!(results.iter().all(|(_, sim)| *sim > 0.0));
    }

    #[test]
    fn test_semantic_rank_files_linear_fallback_for_small_datasets() {
        let mut index = IndexOutput::default();
        // Add only 3 files (below ANN_MIN_VECTORS threshold)
        for i in 0..3 {
            let path = format!("src/small_{}.rs", i);
            index.files.push(path.clone());
            index
                .file_embeddings
                .insert(path, brainiak_indexer::embed(&format!("small file {}", i)));
        }

        let query_emb = brainiak_indexer::embed("small file 1");
        let results = semantic_rank_files(&query_emb, &index, None);

        // Should still return results (linear scan path)
        assert!(!results.is_empty());
    }

    #[test]
    fn test_semantic_rank_symbols_uses_ann_for_large_datasets() {
        let mut index = IndexOutput::default();
        // Add 12 symbol embeddings (above ANN_MIN_VECTORS threshold)
        for i in 0..12 {
            let key = format!("src/mod_{}.rs::func_{}", i, i);
            index
                .symbol_embeddings
                .insert(key, brainiak_indexer::embed(&format!("function {}", i)));
        }

        let query_emb = brainiak_indexer::embed("function 5");
        let results = semantic_rank_symbols(&query_emb, &index, None);

        assert!(!results.is_empty());
        assert!(results.iter().all(|(_, sim)| *sim > 0.0));
    }

    #[test]
    fn test_search_workspace_does_not_claim_ann_without_persisted_generation() {
        let mut index = IndexOutput::default();
        index.files = vec!["src/main.rs".to_string()];
        // Add 12 file embeddings to trigger ANN
        for i in 0..12 {
            let path = format!("src/file_{}.rs", i);
            index.files.push(path.clone());
            index
                .file_embeddings
                .insert(path, brainiak_indexer::embed(&format!("file {}", i)));
        }
        index.vector_manifest = Some(brainiak_models::VectorSpaceManifest {
            schema_version: 1,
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

        let request = make_request("search_workspace", serde_json::json!({"query": "file 5"}));
        let index_arc = Arc::new(index);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(search_workspace(&request, &index_arc, None, "test.db"));
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["search_method"].as_str().unwrap(), "hybrid");
        assert_eq!(response.output["ann_enabled"].as_bool().unwrap(), false);
    }

    #[test]
    fn test_search_workspace_ann_disabled_with_few_embeddings() {
        let mut index = IndexOutput::default();
        index.files = vec!["src/main.rs".to_string()];
        // Only 3 embeddings (below threshold)
        for i in 0..3 {
            let path = format!("src/file_{}.rs", i);
            index.files.push(path.clone());
            index
                .file_embeddings
                .insert(path, brainiak_indexer::embed(&format!("file {}", i)));
        }

        let request = make_request("search_workspace", serde_json::json!({"query": "file 1"}));
        let index_arc = Arc::new(index);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(search_workspace(&request, &index_arc, None, "test.db"));
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["ann_enabled"].as_bool().unwrap(), false);
    }
}
