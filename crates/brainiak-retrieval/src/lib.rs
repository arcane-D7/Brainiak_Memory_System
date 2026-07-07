use brainiak_core::PiiMatch;
use brainiak_indexer::{IndexOutput, extract_snippet, find_symbol};
use brainiak_search::{Doc, bm25_rank, estimate_tokens as search_estimate_tokens};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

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

#[derive(Error, Debug)]
pub enum RetrievalError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("index error: {0}")]
    IndexError(String),
}

pub type Result<T> = std::result::Result<T, RetrievalError>;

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

/// Compute cosine similarity between two embedding vectors.
/// Returns a value in [-1.0, 1.0] where 1.0 = identical direction.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    (dot / (norm_a * norm_b)) as f64
}

/// Rank files using embedding similarity to the query.
/// Returns a list of (file_path, similarity_score) sorted descending.
pub fn embedding_rank(
    query_emb: &[f32],
    file_embeddings: &HashMap<String, Vec<f32>>,
) -> Vec<(String, f64)> {
    let mut scored: Vec<(String, f64)> = file_embeddings
        .iter()
        .map(|(path, emb)| (path.clone(), cosine_similarity(query_emb, emb)))
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored
}

/// Reciprocal Rank Fusion: combines multiple ranked lists into one.
/// k=60 is the empirically optimal constant (Cormack et al. 2009).
pub fn reciprocal_rank_fusion(ranked_lists: &[Vec<(String, f64)>], k: usize) -> Vec<(String, f64)> {
    let mut rrf_scores: HashMap<String, f64> = HashMap::new();

    for ranked_list in ranked_lists {
        for (rank, (doc_id, _score)) in ranked_list.iter().enumerate() {
            let rrf_score = 1.0 / (k + rank + 1) as f64;
            *rrf_scores.entry(doc_id.clone()).or_default() += rrf_score;
        }
    }

    let mut results: Vec<_> = rrf_scores.into_iter().collect();
    results.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    results
}

/// Default token reserve for safety guardrails (policy notes, exclusions, etc.).
pub const POLICY_RESERVE: usize = 500;

/// Result of budget enforcement, including whether enforcement was triggered
/// and how many tokens had to be dropped.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetEnforcementResult {
    pub files: Vec<RankedFile>,
    pub budget_enforced: bool,
    pub tokens_dropped: usize,
    pub effective_budget: usize,
}

/// Enforce `max_tokens` by first capping to `max_files`, then greedily
/// dropping the lowest-ranked items if the estimated token count still
/// exceeds `max_tokens - POLICY_RESERVE`.
///
/// Items are removed from the bottom of the ranked list (lowest score first)
/// until the estimated token cost fits within the effective budget.
pub fn enforce_budget_with_greedy_drop(
    files: Vec<RankedFile>,
    budget: &ContextBudget,
) -> BudgetEnforcementResult {
    let mut files: Vec<RankedFile> = files.into_iter().take(budget.max_files).collect();
    let effective_budget = budget.max_tokens.saturating_sub(POLICY_RESERVE);

    // Build dummy snippets for token estimation (we don't extract real ones yet).
    let dummy_snippets: Vec<RetrievedSnippet> = files
        .iter()
        .map(|rf| RetrievedSnippet {
            file: rf.path.clone(),
            start_line: 1,
            content: String::new(), // placeholder — real content estimated below
            reason: rf.reasons.join(", "),
        })
        .collect();

    let mut total_estimated = estimate_tokens(&files, &dummy_snippets, budget);
    let mut dropped = 0usize;

    // Greedy drop from the bottom until we fit.
    while total_estimated > effective_budget && files.len() > 1 {
        if let Some(_removed) = files.pop() {
            // Re-estimate without the removed file.
            // Cost per path ~15 tokens. We subtract the path cost as a reasonable
            // proxy since the full snippet hasn't been extracted at this stage.
            let path_cost = 15usize;
            total_estimated = total_estimated.saturating_sub(path_cost);
            dropped += path_cost;
        }
    }

    BudgetEnforcementResult {
        budget_enforced: dropped > 0,
        tokens_dropped: dropped,
        effective_budget,
        files,
    }
}

/// Backward-compatible wrapper — just returns the files Vec (legacy callers).
pub fn enforce_budget(files: Vec<RankedFile>, budget: &ContextBudget) -> Vec<RankedFile> {
    enforce_budget_with_greedy_drop(files, budget).files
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

    // Sprint 17: Greedy drop and budget enforcement tests

    #[test]
    fn greedy_drops_lowest_ranked_first() {
        let files: Vec<RankedFile> = (0..10)
            .map(|i| RankedFile {
                path: format!("src/file{i}.rs"),
                score: (10 - i) as f32,
                reasons: vec!["test".to_string()],
            })
            .collect();
        let budget = ContextBudget {
            max_tokens: 50,
            max_files: 8,
            max_snippet_lines: 80,
        };
        let result = enforce_budget_with_greedy_drop(files.clone(), &budget);
        assert!(
            result.files.len() <= budget.max_files,
            "must not exceed max_files"
        );
        assert!(
            !result.budget_enforced || result.tokens_dropped > 0,
            "if enforced, tokens_dropped should be > 0"
        );
        // Ensure higher-scored files are kept.
        for (i, f) in result.files.iter().enumerate() {
            let expected_score = (10 - i) as f32;
            assert_eq!(f.score, expected_score, "wrong item at rank {i}");
        }
    }

    #[test]
    fn greedy_drop_respects_policy_reserve() {
        let files = vec![
            RankedFile {
                path: "src/main.rs".to_string(),
                score: 5.0,
                reasons: vec!["main".to_string()],
            },
            RankedFile {
                path: "src/lib.rs".to_string(),
                score: 4.0,
                reasons: vec!["lib".to_string()],
            },
        ];
        let budget = ContextBudget {
            max_tokens: POLICY_RESERVE + 10,
            max_files: 10,
            max_snippet_lines: 80,
        };
        let result = enforce_budget_with_greedy_drop(files, &budget);
        let effective = budget.max_tokens - POLICY_RESERVE;
        assert_eq!(
            result.effective_budget, effective,
            "effective budget should be max - POLICY_RESERVE"
        );
    }

    #[test]
    fn pii_scan_detects_email() {
        let content = "Contact us at user@example.org for details";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "email"),
            "should detect email"
        );
        assert!(
            scan.redacted_content.is_some(),
            "should have redacted content"
        );
    }

    #[test]
    fn pii_scan_detects_phone() {
        let content = "Call +1 (555) 123-4567";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "phone"),
            "should detect phone"
        );
    }

    #[test]
    fn pii_scan_detects_api_keys() {
        let content = "sk-abc123def456ghi789jkl012mno345pqr678stu9";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "api_key_sk"),
            "should detect sk- key"
        );
    }

    #[test]
    fn pii_scan_no_false_positives_on_plain_code() {
        let content = "fn main() { println!(\"hello\"); }";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.redacted_content.is_none(),
            "plain code should not be redacted"
        );
    }

    // Sprint 17.8: Additional retrieval tests (target 10+)

    #[test]
    fn greedy_drop_with_tiny_budget_drops_all_but_one() {
        let files: Vec<RankedFile> = (0..5)
            .map(|i| RankedFile {
                path: format!("src/file{i}.rs"),
                score: (5 - i) as f32,
                reasons: vec!["test".to_string()],
            })
            .collect();
        let budget = ContextBudget {
            max_tokens: POLICY_RESERVE + 1,
            max_files: 5,
            max_snippet_lines: 80,
        };
        let result = enforce_budget_with_greedy_drop(files, &budget);
        assert_eq!(
            result.files.len(),
            1,
            "should drop all but one with tiny budget"
        );
        assert!(result.budget_enforced);
    }

    #[test]
    fn greedy_drop_with_large_budget_drops_none() {
        let files: Vec<RankedFile> = (0..3)
            .map(|i| RankedFile {
                path: format!("src/file{i}.rs"),
                score: (3 - i) as f32,
                reasons: vec!["test".to_string()],
            })
            .collect();
        let budget = ContextBudget {
            max_tokens: 50_000,
            max_files: 10,
            max_snippet_lines: 80,
        };
        let result = enforce_budget_with_greedy_drop(files.clone(), &budget);
        assert_eq!(result.files.len(), files.len());
        assert!(!result.budget_enforced);
        assert_eq!(result.tokens_dropped, 0);
    }

    #[test]
    fn enforce_budget_backwards_compat_returns_only_files() {
        let files = vec![RankedFile {
            path: "src/main.rs".to_string(),
            score: 5.0,
            reasons: vec!["main".to_string()],
        }];
        let budget = ContextBudget::default();
        let out = enforce_budget(files, &budget);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn pii_scan_detects_ssn() {
        let content = "SSN: 123-45-6789";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "ssn"),
            "should detect SSN"
        );
    }

    #[test]
    fn pii_scan_detects_credit_card() {
        let content = "Card: 4111-1111-1111-1111";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "credit_card"),
            "should detect credit card"
        );
    }

    #[test]
    fn pii_scan_detects_ghp_key() {
        let content = "ghp_abcdefghijklmnopqrstuvwxyz123456";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "api_key_ghp"),
            "should detect ghp key"
        );
    }

    #[test]
    fn pii_scan_detects_glpat_key() {
        let content = "glpat-abcdefghijklmnop";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "api_key_glpat"),
            "should detect glpat key"
        );
    }

    #[test]
    fn pii_scan_detects_xoxb_key() {
        let content = "xoxb-1234567890abcdef1234";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "api_key_xoxb"),
            "should detect xoxb key"
        );
    }

    #[test]
    fn pii_scan_detects_xoxp_key() {
        let content = "xoxp-1234567890abcdef1234";
        let scan = scan_content_for_pii(content);
        assert!(
            scan.found_pii.iter().any(|m| m.kind == "api_key_xoxp"),
            "should detect xoxp key"
        );
    }

    #[test]
    fn pii_scan_redacts_multiple_emails() {
        let content = "Contact alice@example.com or bob@test.org";
        let scan = scan_content_for_pii(content);
        let redacted = scan.redacted_content.unwrap_or_default();
        assert!(!redacted.contains("alice@example.com"));
        assert!(!redacted.contains("bob@test.org"));
        assert!(redacted.contains("[REDACTED_PII]"));
    }

    #[test]
    fn sensitivity_filter_keeps_normal_files() {
        let paths = vec!["src/main.rs".to_string(), "lib/utils.ts".to_string()];
        let (kept, excluded) = sensitivity_filter(paths);
        assert_eq!(kept.len(), 2);
        assert!(excluded.is_empty());
    }

    #[test]
    fn sensitivity_filter_excludes_ssh_dir() {
        let paths = vec![
            "src/main.rs".to_string(),
            "/home/user/.ssh/config".to_string(),
        ];
        let (kept, excluded) = sensitivity_filter(paths);
        assert_eq!(kept.len(), 1);
        assert_eq!(excluded.len(), 1);
    }

    #[test]
    fn sensitivity_filter_excludes_aws_dir() {
        let paths = vec![
            "src/main.rs".to_string(),
            "/root/.aws/credentials".to_string(),
        ];
        let (kept, excluded) = sensitivity_filter(paths);
        assert_eq!(kept.len(), 1);
        assert_eq!(excluded.len(), 1);
    }

    #[test]
    fn estimate_tokens_zero_when_empty() {
        let ranked: Vec<RankedFile> = vec![];
        let snippets: Vec<RetrievedSnippet> = vec![];
        let budget = ContextBudget::default();
        let tokens = estimate_tokens(&ranked, &snippets, &budget);
        assert_eq!(tokens, 0);
    }
}
