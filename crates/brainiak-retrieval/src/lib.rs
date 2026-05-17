use brainiak_indexer::{extract_snippet, find_symbol, IndexOutput};
use brainiak_search::{bm25_rank, estimate_tokens as search_estimate_tokens, Doc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextBudget {
    pub max_tokens: usize,
    pub max_files: usize,
    pub max_snippet_lines: usize,
}

impl Default for ContextBudget {
    fn default() -> Self {
        Self {
            max_tokens: 12_000,
            max_files: 8,
            max_snippet_lines: 80,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedFile {
    pub path: String,
    pub score: f32,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetrievedSnippet {
    pub file: String,
    pub start_line: usize,
    pub content: String,
    pub reason: String,
}

// ---------------------------------------------------------------------------
// Ranking
// ---------------------------------------------------------------------------

/// Rank workspace files against a task description using:
/// 1. **BM25** over (path tokens + symbol names) — principal signal.
/// 2. **Symbol proximity** — files containing symbols matching the task.
/// 3. **Git recency** — files changed in recent commits get a recency bonus.
///
/// Pass `recent_changes` as the output of `brainiak_git::recently_changed_files`,
/// or an empty slice when git is not available.
pub fn hybrid_rank(index: &IndexOutput, task: &str, recent_changes: &[String]) -> Vec<RankedFile> {
    let symbols = find_symbol(index, task);

    // Build BM25 document corpus: each file's "text" is its path components
    // plus any symbol names defined in it.
    let docs: Vec<Doc> = index
        .files
        .iter()
        .map(|path| {
            let path_text = path.replace(['/', '\\', '.', '-', '_'], " ");
            let sym_text: String = symbols
                .iter()
                .filter(|s| &s.file == path)
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            Doc::new(path.as_str(), format!("{path_text} {sym_text}"))
        })
        .collect();

    // BM25 scores — empty when there are no query terms.
    let bm25: Vec<(String, f32)> = bm25_rank(task, &docs);
    let bm25_map: std::collections::HashMap<&str, f32> =
        bm25.iter().map(|(id, s)| (id.as_str(), *s)).collect();

    let mut ranked: Vec<RankedFile> = index
        .files
        .iter()
        .filter_map(|path| {
            let bm25_score = *bm25_map.get(path.as_str()).unwrap_or(&0.0);
            let symbol_score =
                symbols.iter().filter(|s| &s.file == path).count() as f32 * 1.5;
            let git_score = if recent_changes.iter().any(|f| f == path) {
                2.0
            } else {
                0.0
            };

            let total = bm25_score + symbol_score + git_score;
            if total == 0.0 {
                return None;
            }

            let mut reasons = Vec::new();
            if bm25_score > 0.0 {
                reasons.push(format!("bm25({bm25_score:.2})"));
            }
            if symbol_score > 0.0 {
                reasons.push("symbol match".to_string());
            }
            if git_score > 0.0 {
                reasons.push("recent git change".to_string());
            }

            Some(RankedFile {
                path: path.clone(),
                score: total,
                reasons,
            })
        })
        .collect();

    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    ranked
}

pub fn enforce_budget(files: Vec<RankedFile>, budget: &ContextBudget) -> Vec<RankedFile> {
    files.into_iter().take(budget.max_files).collect()
}

// ---------------------------------------------------------------------------
// Snippet extraction
// ---------------------------------------------------------------------------

/// Extracts real snippets for the given ranked files.
/// Returns at most `max_files` snippets, each at most `budget.max_snippet_lines` lines.
pub fn extract_snippets(files: &[RankedFile], budget: &ContextBudget) -> Vec<RetrievedSnippet> {
    files
        .iter()
        .take(budget.max_files)
        .filter_map(|rf| {
            let content = extract_snippet(&rf.path, 1, budget.max_snippet_lines).ok()?;
            Some(RetrievedSnippet {
                file: rf.path.clone(),
                start_line: 1,
                content,
                reason: rf.reasons.join(", "),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Sensitivity filter
// ---------------------------------------------------------------------------

pub fn sensitivity_filter(paths: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut excluded = Vec::new();
    for p in paths {
        let low = p.to_lowercase();
        if low.contains(".env")
            || low.contains("secrets")
            || low.contains("id_rsa")
            || low.contains("id_ed25519")
            || low.contains("/.ssh/")
            || low.contains("/.aws/")
        {
            excluded.push(p);
        } else {
            kept.push(p);
        }
    }
    (kept, excluded)
}

// ---------------------------------------------------------------------------
// Token estimation
// ---------------------------------------------------------------------------

/// Estimate total tokens for a context pack.
///
/// Uses a calibrated word-count + punctuation + camelCase formula from
/// `brainiak_search::estimate_tokens` which is more accurate than `chars/4`
/// for mixed code and natural language.
pub fn estimate_tokens(
    ranked: &[RankedFile],
    snippets: &[RetrievedSnippet],
    budget: &ContextBudget,
) -> usize {
    // ~15 tokens per path (brackets + separators + path tokens).
    let path_tokens: usize = ranked.len() * 15;
    let snippet_tokens: usize = snippets
        .iter()
        .map(|s| search_estimate_tokens(&s.content))
        .sum();
    (path_tokens + snippet_tokens).min(budget.max_tokens)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_indexer::IndexOutput;

    #[test]
    fn sensitivity_filter_removes_env() {
        let (kept, excl) = sensitivity_filter(vec![
            "src/app.ts".to_string(),
            ".env.local".to_string(),
            "/home/user/.ssh/id_rsa".to_string(),
        ]);
        assert_eq!(kept, vec!["src/app.ts"]);
        assert_eq!(excl.len(), 2);
    }

    #[test]
    fn hybrid_rank_scores_by_task() {
        let index = IndexOutput {
            files: vec![
                "src/checkout/payment.ts".to_string(),
                "src/auth/login.ts".to_string(),
            ],
            ..Default::default()
        };
        let ranked = hybrid_rank(&index, "fix checkout payment", &[]);
        assert_eq!(ranked[0].path, "src/checkout/payment.ts");
    }
}
