import sys

FILE = r"crates\brainiak-mcp\src\lib.rs"

with open(FILE, "r", encoding="utf-8") as f:
    text = f.read()

# 1. Add import for brainiak_search
import_line = "use brainiak_git;"
new_import = "use brainiak_git;\nuse brainiak_search::{Doc as SearchDoc, bm25_rank as search_bm25};"
# Only add if not already present
if "brainiak_search" not in text:
    text = text.replace(import_line, new_import, 1)

# 2. Replace the search_workspace handler body
old_block = '''        "search_workspace" => {
            let query = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_lowercase();
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10) as usize;
            let kinds: Vec<String> = request
                .args
                .get("kinds")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_else(|| vec!["file".to_string(), "symbol".to_string()]);
            let root_prefix = resolved_project_id
                .as_ref()
                .and_then(|pid| project_root_prefix(&db_path, pid));
            let mut results: Vec<serde_json::Value> = Vec::new();
            
            if kinds.contains(&"file".to_string()) {
                // Fallback: linear scan in memory (storage::Storage::search_workspace_files does not exist)
                let file_matches: Vec<_> = {
                    index
                        .files
                        .iter()
                        .filter(|f| {
                            f.to_lowercase().contains(&query)
                                && root_prefix.as_ref().is_none_or(|rp| f.starts_with(rp))
                        })
                        .take(limit)
                        .map(|f| serde_json::json!({ "kind": "file", "path": f }))
                        .collect()
                };
                results.extend(file_matches);
            }
            
            if kinds.contains(&"symbol".to_string()) {
                let symbol_matches: Vec<_> = index
                    .symbols
                    .iter()
                    .filter(|s| s.name.to_lowercase().contains(&query))
                    .take(limit.saturating_sub(results.len()))
                    .map(|s| serde_json::json!({ "kind": "symbol", "name": s.name, "symbol_kind": s.kind, "file": s.file, "line": s.line }))
                    .collect();
                results.extend(symbol_matches);
            }
            
            let total = results.len();
            Ok(ToolResponse {
                ok: true,
                output: serde_json::json!({
                    "results": results,
                    "total": total,
                    "project_id": resolved_project_id,
                    "search_method": "hybrid",
                }),
            })
        }'''

new_block = '''        "search_workspace" => {
            let query_raw = request
                .args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let query = query_raw.to_lowercase();
            let limit = request
                .args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10) as usize;
            let kinds: Vec<String> = request
                .args
                .get("kinds")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_else(|| vec!["file".to_string(), "symbol".to_string()]);
            let root_prefix = resolved_project_id
                .as_ref()
                .and_then(|pid| project_root_prefix(&db_path, pid));

            // Build unified document list for BM25
            let mut all_docs: Vec<SearchDoc> = Vec::new();
            let mut doc_id_to_kind: std::collections::HashMap<String, &'static str> = std::collections::HashMap::new();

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

            let ranked = if query.is_empty() {
                Vec::new()
            } else {
                search_bm25(&query_raw, &all_docs)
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
                        let parts: Vec<&str> = doc_id.splitn(3, "::").collect();
                        if parts.len() == 3 {
                            results.push(serde_json::json!({
                                "kind": "symbol",
                                "file": parts[1],
                                "name": parts[2],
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
        }'''

if old_block in text:
    text = text.replace(old_block, new_block, 1)
    print("search_workspace handler replaced successfully.")
else:
    print("ERROR: Could not find the old search_workspace block. Aborting.")
    sys.exit(1)

with open(FILE, "w", encoding="utf-8") as f:
    f.write(text)

print("BM25 update applied.")
