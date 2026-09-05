//! Repository-derived retrieval quality corpus (S74-002).
//!
//! Builds a deterministic, labeled task corpus from a workspace index: each
//! query is derived from a test/symbol name, and the relevant document is the
//! file that actually contains the corresponding implementation. This gives
//! ground truth from the repository itself rather than from model cards.
//!
//! Time splitting is deterministic: documents and queries are ordered by a
//! stable hash of their identity, then split so benchmark runs are
//! reproducible from the same index revision.

use brainiak_indexer::IndexOutput;
use brainiak_search::Doc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A labeled retrieval task derived from the repository itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoQuery {
    pub id: String,
    pub query: String,
    pub relevant_file: String,
    pub slice: CorpusSlice,
}

/// Which workspace region a query exercises, per the S74-002 slices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorpusSlice {
    Language,
    Code,
    Memory,
    Mixed,
}

/// A deterministic train/test split of the derived corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusSplit {
    pub revision: String,
    pub queries: Vec<RepoQuery>,
    pub document_paths: Vec<String>,
}

/// How much of the corpus is held out for testing (rest is train/reference).
const TEST_FRACTION_NUMERATOR: usize = 1;
const TEST_FRACTION_DENOMINATOR: usize = 3;

fn stable_hash(value: &str) -> u64 {
    // FNV-1a is stable across runs and platforms for this use.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn slice_for(file: &str, is_test: bool) -> CorpusSlice {
    let lower = file.to_lowercase();
    if is_test {
        CorpusSlice::Code
    } else if lower.contains("memory") || lower.contains("episode") || lower.contains("fact") {
        CorpusSlice::Memory
    } else if lower.ends_with(".rs")
        || lower.ends_with(".ts")
        || lower.ends_with(".tsx")
        || lower.ends_with(".py")
        || lower.ends_with(".go")
        || lower.ends_with(".java")
    {
        CorpusSlice::Language
    } else {
        CorpusSlice::Mixed
    }
}

/// Builds the corpus from an index snapshot.
///
/// Queries come from test symbols (name → relevant file) plus exported
/// symbols when no tests exist for a file. Non-test documents are candidates.
pub fn build_repo_corpus(index: &IndexOutput, revision: &str) -> Result<CorpusSplit, String> {
    if index.file_infos.is_empty() {
        return Err("index contains no files; index the workspace first".to_string());
    }
    let documents: Vec<&brainiak_indexer::FileInfo> = index
        .file_infos
        .iter()
        .filter(|file| !file.is_test && !file.ignored)
        .collect();
    if documents.is_empty() {
        return Err("index contains no non-test documents".to_string());
    }

    // Map each file path to its stable slice.
    let mut file_slice: HashMap<&str, CorpusSlice> = HashMap::new();
    for file in &documents {
        file_slice.insert(file.path.as_str(), slice_for(&file.path, file.is_test));
    }

    let mut queries = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // Primary source of labeled tasks: test symbols. The test name describes
    // behavior; the implementation file it exercises is the relevant doc.
    for symbol in &index.symbols {
        if !is_test_symbol(&symbol.file) || symbol.name.len() < 8 {
            continue;
        }
        let query_text = humanize_symbol_name(&symbol.name);
        if query_text.len() < 8 {
            continue;
        }
        let id = format!(
            "q-{}",
            stable_hash(&format!("{}::{}", symbol.file, symbol.name))
        );
        if !seen.insert(id.clone()) {
            continue;
        }
        let relevant = implementation_target(&symbol.file, &index.file_infos);
        let slice = file_slice
            .get(relevant.as_str())
            .copied()
            .unwrap_or(CorpusSlice::Code);
        queries.push(RepoQuery {
            id,
            query: query_text,
            relevant_file: relevant,
            slice,
        });
    }

    // Fallback when a workspace has no tests: exported symbols name the file.
    if queries.is_empty() {
        for file in &documents {
            let exported = index
                .symbols
                .iter()
                .any(|symbol| symbol.file == file.path && symbol.exported);
            if !exported {
                continue;
            }
            let id = format!("q-{}", stable_hash(&format!("file::{}", file.path)));
            let slice = file_slice
                .get(file.path.as_str())
                .copied()
                .unwrap_or(CorpusSlice::Mixed);
            queries.push(RepoQuery {
                id,
                query: humanize_path(&file.path),
                relevant_file: file.path.clone(),
                slice,
            });
        }
    }

    if queries.is_empty() {
        return Err("could not derive any labeled queries from the index".to_string());
    }

    // Deterministic holdout: sort by stable hash of the query id.
    queries.sort_by(|left, right| {
        stable_hash(&left.id)
            .cmp(&stable_hash(&right.id))
            .then_with(|| left.id.cmp(&right.id))
    });
    let holdout = queries.len() * TEST_FRACTION_NUMERATOR / TEST_FRACTION_DENOMINATOR;
    queries.truncate(holdout.max(1));

    let mut document_paths: Vec<String> = documents.iter().map(|file| file.path.clone()).collect();
    document_paths.sort();

    Ok(CorpusSplit {
        revision: revision.to_string(),
        queries,
        document_paths,
    })
}

/// Converts the corpus into searchable documents for BM25.
pub fn corpus_documents(index: &IndexOutput, split: &CorpusSplit) -> Vec<Doc> {
    split
        .document_paths
        .iter()
        .filter_map(|path| {
            if !index
                .file_infos
                .iter()
                .any(|candidate| &candidate.path == path)
            {
                return None;
            }
            // Searchable text is the path plus its symbols, not raw file
            // content, so the corpus never embeds repository source text
            // into benchmark artifacts (privacy boundary, S75-002).
            let symbols = index
                .symbols
                .iter()
                .filter(|symbol| &symbol.file == path)
                .map(|symbol| symbol.name.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            Some(Doc::new(path.as_str(), format!("{} {}", path, symbols)))
        })
        .collect()
}

fn is_test_symbol(file: &str) -> bool {
    file.contains("tests")
        || file.ends_with("_test.go")
        || file.ends_with(".test.ts")
        || file.ends_with(".test.tsx")
        || file.contains("test_")
}

/// Given a test file, choose the implementation file most likely under test.
/// Deterministic: longest shared prefix wins; ties break alphabetically.
fn implementation_target(test_file: &str, files: &[brainiak_indexer::FileInfo]) -> String {
    let stem = test_file
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(test_file)
        .trim_start_matches("test_")
        .trim_end_matches("_test.go");
    let candidates = files
        .iter()
        .filter(|file| !file.is_test)
        .map(|file| file.path.as_str())
        .collect::<Vec<_>>();
    let stem_lower = stem.to_lowercase();
    candidates
        .iter()
        .max_by_key(|candidate| {
            let candidate_lower = candidate.to_lowercase();
            let shared = candidate_lower
                .chars()
                .zip(stem_lower.chars())
                .take_while(|(left, right)| left == right)
                .count();
            (shared, std::cmp::Reverse(*candidate))
        })
        .map(|candidate| (*candidate).to_string())
        .unwrap_or_else(|| test_file.to_string())
}

/// Converts snake_case / camelCase symbol names into a natural query string.
fn humanize_symbol_name(name: &str) -> String {
    name.chars()
        .map(|character| if character == '_' { ' ' } else { character })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Converts a file path into a natural query string.
fn humanize_path(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .trim_end_matches(
            std::path::Path::new(path)
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| format!(".{extension}"))
                .as_deref()
                .unwrap_or(""),
        )
        .replace(['_', '-'], " ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_indexer::{FileInfo, SymbolInfo};
    use std::collections::HashMap as StdHashMap;

    fn fixture_index() -> IndexOutput {
        IndexOutput {
            files: vec![
                "crates/auth/src/login.rs".to_string(),
                "crates/auth/tests/login_test.rs".to_string(),
                "crates/memory/src/episode.rs".to_string(),
            ],
            file_infos: vec![
                FileInfo {
                    path: "crates/auth/src/login.rs".to_string(),
                    hash_sha256: "a".repeat(64),
                    size_bytes: 100,
                    language: "rust".to_string(),
                    is_test: false,
                    ignored: false,
                },
                FileInfo {
                    path: "crates/auth/tests/login_test.rs".to_string(),
                    hash_sha256: "b".repeat(64),
                    size_bytes: 50,
                    language: "rust".to_string(),
                    is_test: true,
                    ignored: false,
                },
                FileInfo {
                    path: "crates/memory/src/episode.rs".to_string(),
                    hash_sha256: "c".repeat(64),
                    size_bytes: 200,
                    language: "rust".to_string(),
                    is_test: false,
                    ignored: false,
                },
            ],
            symbols: vec![
                SymbolInfo {
                    name: "verify_password_hash".to_string(),
                    kind: "function".to_string(),
                    file: "crates/auth/tests/login_test.rs".to_string(),
                    line: 10,
                    exported: true,
                },
                SymbolInfo {
                    name: "store_episode".to_string(),
                    kind: "function".to_string(),
                    file: "crates/memory/src/episode.rs".to_string(),
                    line: 20,
                    exported: true,
                },
            ],
            import_graph: StdHashMap::new(),
            tests: vec![],
            file_embeddings: StdHashMap::new(),
            symbol_embeddings: StdHashMap::new(),
            symbol_index: StdHashMap::new(),
            symbol_references: StdHashMap::new(),
            vector_manifest: None,
        }
    }

    #[test]
    fn corpus_is_deterministic_and_labels_relevant_files() {
        let index = fixture_index();
        let first = build_repo_corpus(&index, "rev-1").unwrap();
        let second = build_repo_corpus(&index, "rev-1").unwrap();
        assert_eq!(first, second);
        assert!(!first.queries.is_empty());
        assert!(
            first
                .queries
                .iter()
                .all(|query| !query.relevant_file.is_empty())
        );
        assert!(
            first
                .queries
                .iter()
                .all(|query| first.document_paths.contains(&query.relevant_file))
        );
    }

    #[test]
    fn holdout_is_a_fraction_of_derived_queries() {
        let index = fixture_index();
        let split = build_repo_corpus(&index, "rev-1").unwrap();
        let total = split.queries.len();
        // For this tiny fixture the holdout is at least one query.
        assert!(total >= 1);
        assert!(total <= 2);
    }

    #[test]
    fn documents_exclude_repository_source_text() {
        let index = fixture_index();
        let split = build_repo_corpus(&index, "rev-1").unwrap();
        let docs = corpus_documents(&index, &split);
        assert!(!docs.is_empty());
        for doc in &docs {
            // The document text must not contain raw source code markers,
            // only path and symbol names.
            assert!(!doc.text.contains("fn "));
            assert!(!doc.text.contains("{"));
        }
    }

    #[test]
    fn empty_index_is_rejected() {
        let index = IndexOutput::default();
        assert!(build_repo_corpus(&index, "rev-1").is_err());
    }

    #[test]
    fn slices_are_assigned_by_path() {
        let index = fixture_index();
        let split = build_repo_corpus(&index, "rev-1").unwrap();
        let memory_query = split
            .queries
            .iter()
            .find(|query| query.relevant_file.contains("memory"));
        if let Some(query) = memory_query {
            assert_eq!(query.slice, CorpusSlice::Memory);
        }
    }
}
