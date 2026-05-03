use brainiak_indexer::{IndexOutput, extract_snippet, find_symbol};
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

pub fn hybrid_rank(index: &IndexOutput, task: &str, recent_changes: &[String]) -> Vec<RankedFile> {
    let terms: Vec<String> = task.to_lowercase().split_whitespace().map(str::to_string).collect();
    let symbols = find_symbol(index, task);

    let mut ranked: Vec<RankedFile> = index
        .files
        .iter()
        .map(|path| {
            let lower = path.to_lowercase();
            let lexical = terms.iter().filter(|t| lower.contains(t.as_str())).count() as f32;
            let symbol = symbols.iter().filter(|s| s.file == *path).count() as f32 * 1.5;
            let git = if recent_changes.iter().any(|f| f == path) { 2.0 } else { 0.0 };
            let mut reasons = vec![];
            if lexical > 0.0 { reasons.push("lexical match".to_string()); }
            if symbol > 0.0 { reasons.push("symbol proximity".to_string()); }
            if git > 0.0 { reasons.push("recent git change".to_string()); }
            RankedFile { path: path.clone(), score: lexical + symbol + git, reasons }
        })
        .filter(|r| r.score > 0.0)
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

/// Rough estimate: ~3.5 chars/token avg; file path ~50 tokens; snippet ~chars/3.5
pub fn estimate_tokens(ranked: &[RankedFile], snippets: &[RetrievedSnippet], budget: &ContextBudget) -> usize {
    let path_tokens: usize = ranked.len() * 50;
    let snippet_tokens: usize = snippets.iter().map(|s| s.content.len() / 4 + 10).sum();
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
        let mut index = IndexOutput::default();
        index.files = vec!["src/checkout/payment.ts".to_string(), "src/auth/login.ts".to_string()];
        let ranked = hybrid_rank(&index, "fix checkout payment", &[]);
        assert_eq!(ranked[0].path, "src/checkout/payment.ts");
    }
}
