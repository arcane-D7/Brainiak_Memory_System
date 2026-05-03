use brainiak_indexer::{IndexOutput, find_symbol};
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
            max_snippet_lines: 240,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedFile {
    pub path: String,
    pub score: f32,
    pub reasons: Vec<String>,
}

pub fn hybrid_rank(index: &IndexOutput, task: &str, recent_changes: &[String]) -> Vec<RankedFile> {
    let terms: Vec<String> = task.to_lowercase().split_whitespace().map(str::to_string).collect();
    let symbols = find_symbol(index, task);

    let mut ranked: Vec<RankedFile> = index
        .files
        .iter()
        .map(|path| {
            let lower = path.to_lowercase();
            let lexical = terms.iter().filter(|t| lower.contains(t.as_str())).count() as f32;
            let symbol = symbols.iter().filter(|s| s.file == *path).count() as f32;
            let git = if recent_changes.iter().any(|f| f == path) { 1.5 } else { 0.0 };
            let mut reasons = vec![];
            if lexical > 0.0 {
                reasons.push("lexical match".to_string());
            }
            if symbol > 0.0 {
                reasons.push("symbol proximity".to_string());
            }
            if git > 0.0 {
                reasons.push("recent git change".to_string());
            }
            RankedFile {
                path: path.clone(),
                score: lexical + symbol + git,
                reasons,
            }
        })
        .filter(|r| r.score > 0.0)
        .collect();

    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    ranked
}

pub fn enforce_budget(files: Vec<RankedFile>, budget: &ContextBudget) -> Vec<RankedFile> {
    files.into_iter().take(budget.max_files).collect()
}

pub fn sensitivity_filter(paths: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut kept = Vec::new();
    let mut excluded = Vec::new();
    for p in paths {
        let low = p.to_lowercase();
        if low.contains(".env") || low.contains("secrets") || low.contains("id_rsa") {
            excluded.push(p);
        } else {
            kept.push(p);
        }
    }
    (kept, excluded)
}

pub fn estimate_tokens(file_count: usize, snippet_count: usize, budget: &ContextBudget) -> usize {
    let estimate = file_count.saturating_mul(900) + snippet_count.saturating_mul(180);
    estimate.min(budget.max_tokens)
}
