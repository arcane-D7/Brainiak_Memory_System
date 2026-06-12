use brainiak_core::PiiMatch;
use brainiak_indexer::{IndexOutput, extract_snippet, find_symbol};
use brainiak_search::{Doc, bm25_rank, estimate_tokens as search_estimate_tokens};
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
            let symbol_score = symbols.iter().filter(|s| &s.file == path).count() as f32 * 1.5;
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
// PII content scanning
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentScanResult {
    pub found_pii: Vec<PiiMatch>,
    pub redacted_content: Option<String>,
}

/// Scan text content for common PII patterns.
///
/// Detected patterns:
/// - Email addresses
/// - Phone numbers (US-style and international)
/// - Social Security Numbers (SSN)
/// - Credit card numbers (major brands)
/// - API keys: `sk-...`, `ghp_...`, `glpat-...`, `xoxb-...`, `xoxp-...`
pub fn scan_content_for_pii(content: &str) -> ContentScanResult {
    let mut found = Vec::new();
    let mut redacted = content.to_string();

    // Helper to record a match and redact it.
    let mut record = |kind: &str, pattern: &regex::Regex| {
        for mat in pattern.find_iter(content) {
            found.push(PiiMatch {
                kind: kind.to_string(),
                matched: mat.as_str().to_string(),
            });
            redacted = redacted.replace(mat.as_str(), "[REDACTED_PII]");
        }
    };

    // Email addresses
    let email_re =
        regex::Regex::new(r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}").expect("valid regex");
    record("email", &email_re);

    // Phone numbers (loose match for US/international styles)
    let phone_re = regex::Regex::new(r"(?:\+?1[-.\s]?)?\(?\d{3}\)?[-.\s]?\d{3}[-.\s]?\d{4}")
        .expect("valid regex");
    record("phone", &phone_re);

    // SSN patterns (XXX-XX-XXXX or XXX XX XXXX)
    let ssn_re = regex::Regex::new(r"\b\d{3}[-\s]?\d{2}[-\s]?\d{4}\b").expect("valid regex");
    record("ssn", &ssn_re);

    // Credit card numbers (13-19 digits, with optional dashes/spaces)
    let cc_re =
        regex::Regex::new(r"\b(?:\d{4}[-\s]?){3,4}\d{1,4}\b|\b\d{13,19}\b").expect("valid regex");
    record("credit_card", &cc_re);

    // API key patterns
    let sk_re = regex::Regex::new(r"\bsk-[a-zA-Z0-9]{20,}\b").expect("valid regex");
    record("api_key_sk", &sk_re);

    let ghp_re = regex::Regex::new(r"\bghp_[a-zA-Z0-9]{30,}\b").expect("valid regex");
    record("api_key_ghp", &ghp_re);

    let glpat_re = regex::Regex::new(r"\bglpat-[a-zA-Z0-9_-]{10,}\b").expect("valid regex");
    record("api_key_glpat", &glpat_re);

    let xoxb_re = regex::Regex::new(r"\bxoxb-[a-zA-Z0-9]{10,}\b").expect("valid regex");
    record("api_key_xoxb", &xoxb_re);

    let xoxp_re = regex::Regex::new(r"\bxoxp-[a-zA-Z0-9]{10,}\b").expect("valid regex");
    record("api_key_xoxp", &xoxp_re);

    ContentScanResult {
        found_pii: found,
        redacted_content: if redacted != content {
            Some(redacted)
        } else {
            None
        },
    }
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
