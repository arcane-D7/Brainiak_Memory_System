use brainiak_core::PiiMatch;
use brainiak_indexer::{IndexOutput, extract_snippet, find_symbol};
use brainiak_models::{EmbeddingEngine, RerankRequest, RerankerProvider};
use brainiak_search::{Doc, bm25_rank, estimate_tokens as search_estimate_tokens};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalCacheKey {
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub index_generation: u64,
    pub vector_space_namespace: String,
    pub source_content_hash: String,
    pub query: String,
    pub parameters_hash: String,
}

impl RetrievalCacheKey {
    pub fn validate(&self) -> Result<()> {
        if self.workspace_id.trim().is_empty()
            || self.vector_space_namespace.trim().is_empty()
            || self.source_content_hash.trim().is_empty()
            || self.query.trim().is_empty()
            || self.parameters_hash.trim().is_empty()
        {
            return Err(RetrievalError::IndexError(
                "retrieval cache identity fields must not be empty".to_string(),
            ));
        }
        Ok(())
    }

    pub fn cache_namespace(&self) -> Result<String> {
        self.validate()?;
        let bytes = serde_json::to_vec(self)
            .map_err(|error| RetrievalError::IndexError(error.to_string()))?;
        let digest = sha2::Sha256::digest(bytes);
        Ok(format!("{:x}", digest))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetrievalExecutionPath {
    EmbeddingOnly,
    EmbeddingPlusReranker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetrievalStage {
    Exact,
    Bm25,
    Dense,
    Graph,
    Reranker,
    Context,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalStageMetadata {
    pub order: Vec<RetrievalStage>,
    pub exact_candidates: usize,
    pub bm25_candidates: usize,
    pub dense_candidates: usize,
    pub graph_expanded_candidates: usize,
    pub reranker_candidates: usize,
    pub context_candidates: usize,
}

#[derive(Debug, Clone)]
pub struct RetrievalOrchestrationRequest {
    pub exact_candidates: Vec<RetrievalCandidate>,
    pub bm25_candidates: Vec<RetrievalCandidate>,
    pub dense_candidates: Vec<RetrievalCandidate>,
    pub graph_candidates: Vec<RetrievalCandidate>,
    pub graph_neighbors: HashMap<String, Vec<String>>,
    pub graph_seed_limit: usize,
    pub context_limit: usize,
    pub policy: RerankerPolicy,
    pub lexical_confidence: Option<f32>,
    pub semantic_ambiguity: Option<f32>,
    pub stack_warm: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrchestratedRetrievalResult {
    pub result: RetrievalResult,
    pub stages: RetrievalStageMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RerankerPolicy {
    Never,
    Explicit,
    LowLexicalConfidence {
        threshold: f32,
    },
    HighSemanticAmbiguity {
        threshold: f32,
    },
    WarmStack,
    Any {
        lexical_threshold: f32,
        ambiguity_threshold: f32,
    },
}

impl RerankerPolicy {
    fn decide(
        &self,
        lexical_confidence: Option<f32>,
        semantic_ambiguity: Option<f32>,
        stack_warm: bool,
    ) -> RerankerDecision {
        let (selected, reason) = match self {
            Self::Never => (false, "reranking disabled by policy".to_string()),
            Self::Explicit => (true, "reranking explicitly requested".to_string()),
            Self::LowLexicalConfidence { threshold } => {
                let selected = lexical_confidence.is_some_and(|value| value < *threshold);
                (
                    selected,
                    if selected {
                        format!("lexical confidence is below threshold {threshold:.3}")
                    } else {
                        format!("lexical confidence is not below threshold {threshold:.3}")
                    },
                )
            }
            Self::HighSemanticAmbiguity { threshold } => {
                let selected = semantic_ambiguity.is_some_and(|value| value >= *threshold);
                (
                    selected,
                    if selected {
                        format!("semantic ambiguity meets threshold {threshold:.3}")
                    } else {
                        format!("semantic ambiguity does not meet threshold {threshold:.3}")
                    },
                )
            }
            Self::WarmStack => (
                stack_warm,
                if stack_warm {
                    "reranker role is warm in the active stack".to_string()
                } else {
                    "reranker role is not warm in the active stack".to_string()
                },
            ),
            Self::Any {
                lexical_threshold,
                ambiguity_threshold,
            } => {
                let low_lexical =
                    lexical_confidence.is_some_and(|value| value < *lexical_threshold);
                let ambiguous =
                    semantic_ambiguity.is_some_and(|value| value >= *ambiguity_threshold);
                let selected = low_lexical || ambiguous || stack_warm;
                (
                    selected,
                    if selected {
                        "at least one configured reranking trigger matched".to_string()
                    } else {
                        "no configured reranking trigger matched".to_string()
                    },
                )
            }
        };
        RerankerDecision {
            policy: self.clone(),
            selected,
            reason,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RerankerDecision {
    pub policy: RerankerPolicy,
    pub selected: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrievalPathMetadata {
    pub path: RetrievalExecutionPath,
    pub candidate_limit: usize,
    pub reranker_invoked: bool,
    pub embedding_model: String,
    pub reranker_model: Option<String>,
    pub embedding_latency_ms: u64,
    pub reranker_latency_ms: Option<u64>,
    pub reranker_decision: RerankerDecision,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrievalCandidate {
    pub id: String,
    pub text: String,
    #[serde(skip)]
    pub embedding: Vec<f32>,
    pub score: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrievalResult {
    pub candidates: Vec<RetrievalCandidate>,
    pub metadata: RetrievalPathMetadata,
}

struct EmbeddingRun {
    candidates: Vec<RetrievalCandidate>,
    model: String,
    latency_ms: u64,
}

pub struct RetrievalPipeline {
    embedding: Arc<EmbeddingEngine>,
    reranker: Option<Arc<dyn RerankerProvider>>,
    reranker_candidate_limit: usize,
}

impl RetrievalPipeline {
    pub fn new(
        embedding: Arc<EmbeddingEngine>,
        reranker: Option<Arc<dyn RerankerProvider>>,
        reranker_candidate_limit: usize,
    ) -> Result<Self> {
        if reranker_candidate_limit == 0 {
            return Err(RetrievalError::IndexError(
                "reranker candidate limit must be greater than zero".to_string(),
            ));
        }
        if reranker_candidate_limit > 100 {
            return Err(RetrievalError::IndexError(
                "reranker candidate limit must not exceed 100".to_string(),
            ));
        }
        Ok(Self {
            embedding,
            reranker,
            reranker_candidate_limit,
        })
    }

    pub async fn retrieve(
        &self,
        query: &str,
        candidates: Vec<RetrievalCandidate>,
        use_reranker: bool,
    ) -> Result<RetrievalResult> {
        let policy = if use_reranker {
            RerankerPolicy::Explicit
        } else {
            RerankerPolicy::Never
        };
        self.retrieve_with_policy(query, candidates, policy, None, None, false)
            .await
    }

    pub async fn retrieve_with_policy(
        &self,
        query: &str,
        candidates: Vec<RetrievalCandidate>,
        policy: RerankerPolicy,
        lexical_confidence: Option<f32>,
        semantic_ambiguity: Option<f32>,
        stack_warm: bool,
    ) -> Result<RetrievalResult> {
        if query.trim().is_empty() {
            return Err(RetrievalError::IndexError(
                "retrieval query must not be empty".to_string(),
            ));
        }
        let embedding_run = self.embed_and_score(query, candidates).await?;
        self.apply_reranker(
            query,
            embedding_run,
            policy,
            lexical_confidence,
            semantic_ambiguity,
            stack_warm,
        )
        .await
    }

    async fn embed_and_score(
        &self,
        query: &str,
        mut candidates: Vec<RetrievalCandidate>,
    ) -> Result<EmbeddingRun> {
        let embedding_started = Instant::now();
        let query_embedding = self
            .embedding
            .embed(vec![query.to_string()])
            .await
            .map_err(|error| RetrievalError::IndexError(error.to_string()))?;
        let embedding_latency_ms = embedding_started.elapsed().as_millis() as u64;
        let query_vector = query_embedding.embeddings.first().ok_or_else(|| {
            RetrievalError::IndexError("embedding provider returned no query vector".to_string())
        })?;
        for candidate in &mut candidates {
            if candidate.embedding.len() != query_vector.len()
                || candidate.embedding.is_empty()
                || candidate.embedding.iter().any(|value| !value.is_finite())
            {
                return Err(RetrievalError::IndexError(format!(
                    "candidate '{}' embedding is incompatible with the query vector",
                    candidate.id
                )));
            }
            candidate.score = cosine_similarity(query_vector, &candidate.embedding) as f32;
        }
        candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
        Ok(EmbeddingRun {
            candidates,
            model: query_embedding.model,
            latency_ms: embedding_latency_ms,
        })
    }

    async fn apply_reranker(
        &self,
        query: &str,
        embedding_run: EmbeddingRun,
        policy: RerankerPolicy,
        lexical_confidence: Option<f32>,
        semantic_ambiguity: Option<f32>,
        stack_warm: bool,
    ) -> Result<RetrievalResult> {
        let EmbeddingRun {
            mut candidates,
            model: embedding_model,
            latency_ms: embedding_latency_ms,
        } = embedding_run;
        let rerank_candidates = candidates
            .iter()
            .take(self.reranker_candidate_limit)
            .map(|candidate| candidate.text.clone())
            .collect::<Vec<_>>();
        let decision = policy.decide(lexical_confidence, semantic_ambiguity, stack_warm);
        let Some(reranker) = self.reranker.as_ref().filter(|_| decision.selected) else {
            return Ok(RetrievalResult {
                candidates,
                metadata: RetrievalPathMetadata {
                    path: RetrievalExecutionPath::EmbeddingOnly,
                    candidate_limit: self.reranker_candidate_limit,
                    reranker_invoked: false,
                    embedding_model,
                    reranker_model: None,
                    embedding_latency_ms,
                    reranker_latency_ms: None,
                    reranker_decision: decision,
                },
            });
        };
        let rerank_started = Instant::now();
        let response = reranker
            .rerank(RerankRequest {
                query: query.to_string(),
                candidates: rerank_candidates,
            })
            .await
            .map_err(|error| RetrievalError::IndexError(error.to_string()))?;
        let reranker_latency_ms = rerank_started.elapsed().as_millis() as u64;
        if response.scores.len() != candidates.len().min(self.reranker_candidate_limit) {
            return Err(RetrievalError::IndexError(
                "reranker score count does not match candidate batch".to_string(),
            ));
        }
        let reranked_count = candidates.len().min(self.reranker_candidate_limit);
        for (candidate, score) in candidates
            .iter_mut()
            .take(reranked_count)
            .zip(response.scores)
        {
            candidate.score = score;
        }
        candidates[..reranked_count].sort_by(|left, right| right.score.total_cmp(&left.score));
        Ok(RetrievalResult {
            candidates,
            metadata: RetrievalPathMetadata {
                path: RetrievalExecutionPath::EmbeddingPlusReranker,
                candidate_limit: self.reranker_candidate_limit,
                reranker_invoked: true,
                embedding_model,
                reranker_model: Some(response.model),
                embedding_latency_ms,
                reranker_latency_ms: Some(reranker_latency_ms),
                reranker_decision: decision,
            },
        })
    }

    /// Execute the documented retrieval order:
    /// exact -> BM25 -> dense -> graph -> optional reranker -> context.
    ///
    /// Exact and BM25 candidates are supplied by their cached/cheap callers;
    /// `dense_candidates` is the authoritative candidate catalog and must
    /// contain embeddings for every candidate that can be graph-expanded.
    pub async fn retrieve_orchestrated(
        &self,
        query: &str,
        request: RetrievalOrchestrationRequest,
    ) -> Result<OrchestratedRetrievalResult> {
        if request.graph_seed_limit == 0 || request.context_limit == 0 {
            return Err(RetrievalError::IndexError(
                "graph seed and context limits must be greater than zero".to_string(),
            ));
        }
        let exact_ids = request
            .exact_candidates
            .iter()
            .map(|candidate| candidate.id.clone())
            .collect::<Vec<_>>();
        let bm25_ids = request
            .bm25_candidates
            .iter()
            .map(|candidate| candidate.id.clone())
            .collect::<Vec<_>>();
        let dense_ids = request
            .dense_candidates
            .iter()
            .map(|candidate| candidate.id.as_str())
            .collect::<std::collections::HashSet<_>>();
        if exact_ids
            .iter()
            .chain(bm25_ids.iter())
            .any(|id| !dense_ids.contains(id.as_str()))
        {
            return Err(RetrievalError::IndexError(
                "exact and BM25 candidates must exist in the dense candidate catalog".to_string(),
            ));
        }

        let dense_candidate_count = request.dense_candidates.len();
        let graph_candidates = request.graph_candidates;
        let graph_neighbors = request.graph_neighbors;
        let graph_seed_limit = request.graph_seed_limit;
        let context_limit = request.context_limit;
        let policy = request.policy;
        let lexical_confidence = request.lexical_confidence;
        let semantic_ambiguity = request.semantic_ambiguity;
        let stack_warm = request.stack_warm;
        let mut embedding_run = self
            .embed_and_score(query, request.dense_candidates)
            .await?;
        let exact_rank = exact_ids
            .iter()
            .enumerate()
            .map(|(rank, id)| (id.as_str(), rank))
            .collect::<HashMap<_, _>>();
        let bm25_rank = bm25_ids
            .iter()
            .enumerate()
            .map(|(rank, id)| (id.as_str(), rank))
            .collect::<HashMap<_, _>>();
        prioritize_cheap_matches(&mut embedding_run.candidates, &exact_rank, &bm25_rank);

        let mut graph_ids = std::collections::HashSet::new();
        for candidate in embedding_run.candidates.iter().take(graph_seed_limit) {
            if let Some(neighbors) = graph_neighbors.get(&candidate.id) {
                graph_ids.extend(neighbors.iter().cloned());
            }
        }
        let existing_ids = embedding_run
            .candidates
            .iter()
            .map(|candidate| candidate.id.clone())
            .collect::<std::collections::HashSet<_>>();
        let graph_catalog = graph_candidates
            .iter()
            .cloned()
            .map(|candidate| (candidate.id.clone(), candidate))
            .collect::<HashMap<_, _>>();
        let mut graph_added = 0;
        for graph_id in graph_ids {
            if !existing_ids.contains(&graph_id)
                && let Some(candidate) = graph_catalog.get(&graph_id)
            {
                embedding_run.candidates.push(candidate.clone());
                graph_added += 1;
            }
        }

        let reranker_candidates = embedding_run
            .candidates
            .len()
            .min(self.reranker_candidate_limit);
        let mut result = self
            .apply_reranker(
                query,
                embedding_run,
                policy,
                lexical_confidence,
                semantic_ambiguity,
                stack_warm,
            )
            .await?;
        let context_candidates = result.candidates.len().min(context_limit);
        result.candidates.truncate(context_limit);
        Ok(OrchestratedRetrievalResult {
            result,
            stages: RetrievalStageMetadata {
                order: vec![
                    RetrievalStage::Exact,
                    RetrievalStage::Bm25,
                    RetrievalStage::Dense,
                    RetrievalStage::Graph,
                    RetrievalStage::Reranker,
                    RetrievalStage::Context,
                ],
                exact_candidates: exact_ids.len(),
                bm25_candidates: bm25_ids.len(),
                dense_candidates: dense_candidate_count,
                graph_expanded_candidates: graph_added,
                reranker_candidates,
                context_candidates,
            },
        })
    }
}

fn prioritize_cheap_matches(
    candidates: &mut [RetrievalCandidate],
    exact_rank: &HashMap<&str, usize>,
    bm25_rank: &HashMap<&str, usize>,
) {
    candidates.sort_by(|left, right| {
        let left_key = exact_rank
            .get(left.id.as_str())
            .map(|rank| (0usize, *rank))
            .or_else(|| bm25_rank.get(left.id.as_str()).map(|rank| (1, *rank)))
            .unwrap_or((2, usize::MAX));
        let right_key = exact_rank
            .get(right.id.as_str())
            .map(|rank| (0usize, *rank))
            .or_else(|| bm25_rank.get(right.id.as_str()).map(|rank| (1, *rank)))
            .unwrap_or((2, usize::MAX));
        left_key
            .cmp(&right_key)
            .then_with(|| right.score.total_cmp(&left.score))
    });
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
    use brainiak_models::{EmbeddingProvider, EmbeddingRequest, EmbeddingResponse, RerankResponse};
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct TestEmbeddingProvider {
        requests: Arc<Mutex<Vec<EmbeddingRequest>>>,
    }

    #[async_trait::async_trait]
    impl EmbeddingProvider for TestEmbeddingProvider {
        async fn embed(&self, request: EmbeddingRequest) -> anyhow::Result<EmbeddingResponse> {
            self.requests.lock().unwrap().push(request.clone());
            Ok(EmbeddingResponse {
                embeddings: vec![vec![1.0, 0.0]; request.input.len()],
                model: request.model,
                usage: None,
                provider_id: None,
                provider_kind: None,
                model_revision: None,
                vector_space_id: None,
            })
        }
    }

    #[derive(Clone)]
    struct TestRerankerProvider {
        requests: Arc<Mutex<Vec<RerankRequest>>>,
        scores: Vec<f32>,
    }

    #[async_trait::async_trait]
    impl RerankerProvider for TestRerankerProvider {
        async fn rerank(&self, request: RerankRequest) -> anyhow::Result<RerankResponse> {
            self.requests.lock().unwrap().push(request);
            Ok(RerankResponse {
                scores: self.scores.clone(),
                model: "test-reranker".to_string(),
            })
        }
    }

    fn test_embedding_engine(requests: Arc<Mutex<Vec<EmbeddingRequest>>>) -> Arc<EmbeddingEngine> {
        Arc::new(
            EmbeddingEngine::new(
                Arc::new(TestEmbeddingProvider { requests }),
                brainiak_models::EmbeddingIdentity {
                    provider_id: "test-provider".to_string(),
                    provider_kind: "test".to_string(),
                    model_id: "test-embedding".to_string(),
                    model_revision: "revision-1".to_string(),
                    vector_space_id: "test-space".to_string(),
                },
                1,
            )
            .unwrap(),
        )
    }

    fn candidate(id: &str, text: &str, embedding: Vec<f32>) -> RetrievalCandidate {
        RetrievalCandidate {
            id: id.to_string(),
            text: text.to_string(),
            embedding,
            score: 0.0,
        }
    }

    #[tokio::test]
    async fn embedding_only_path_uses_dense_scores_without_reranking() {
        let embedding_requests = Arc::new(Mutex::new(Vec::new()));
        let pipeline =
            RetrievalPipeline::new(test_embedding_engine(embedding_requests.clone()), None, 2)
                .unwrap();
        let result = pipeline
            .retrieve(
                "query",
                vec![
                    candidate("far", "far candidate", vec![0.0, 1.0]),
                    candidate("near", "near candidate", vec![1.0, 0.0]),
                ],
                false,
            )
            .await
            .unwrap();

        assert_eq!(result.metadata.path, RetrievalExecutionPath::EmbeddingOnly);
        assert!(!result.metadata.reranker_invoked);
        assert_eq!(result.candidates[0].id, "near");
        assert_eq!(result.candidates[0].score, 1.0);
        assert_eq!(embedding_requests.lock().unwrap()[0].input, vec!["query"]);
    }

    #[tokio::test]
    async fn reranker_path_receives_only_bounded_candidate_pairs() {
        let embedding_requests = Arc::new(Mutex::new(Vec::new()));
        let reranker_requests = Arc::new(Mutex::new(Vec::new()));
        let pipeline = RetrievalPipeline::new(
            test_embedding_engine(embedding_requests.clone()),
            Some(Arc::new(TestRerankerProvider {
                requests: reranker_requests.clone(),
                scores: vec![0.2, 0.9],
            })),
            2,
        )
        .unwrap();
        let result = pipeline
            .retrieve(
                "query",
                vec![
                    candidate("dense-near", "first candidate", vec![1.0, 0.0]),
                    candidate("dense-second", "second candidate", vec![0.8, 0.6]),
                    candidate("outside-pool", "third candidate", vec![0.0, 1.0]),
                ],
                true,
            )
            .await
            .unwrap();

        assert_eq!(
            result.metadata.path,
            RetrievalExecutionPath::EmbeddingPlusReranker
        );
        assert!(result.metadata.reranker_invoked);
        assert_eq!(
            result.metadata.reranker_model.as_deref(),
            Some("test-reranker")
        );
        assert_eq!(result.candidates[0].id, "dense-second");
        assert_eq!(result.candidates[1].id, "dense-near");
        assert_eq!(result.candidates[2].id, "outside-pool");
        assert_eq!(result.candidates[2].score, 0.0);
        assert_eq!(embedding_requests.lock().unwrap().len(), 1);
        let rerank_request = reranker_requests.lock().unwrap().pop().unwrap();
        assert_eq!(rerank_request.query, "query");
        assert_eq!(
            rerank_request.candidates,
            vec!["first candidate", "second candidate"]
        );
    }

    #[tokio::test]
    async fn orchestrated_retrieval_preserves_stage_order_and_context_limit() {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let pipeline = RetrievalPipeline::new(test_embedding_engine(requests), None, 2).unwrap();
        let mut graph_neighbors = HashMap::new();
        graph_neighbors.insert("exact-match".to_string(), vec!["graph-related".to_string()]);
        let result = pipeline
            .retrieve_orchestrated(
                "query",
                RetrievalOrchestrationRequest {
                    exact_candidates: vec![candidate("exact-match", "exact match", vec![1.0, 0.0])],
                    bm25_candidates: vec![candidate("bm25-match", "bm25 match", vec![1.0, 0.0])],
                    dense_candidates: vec![
                        candidate("dense-match", "dense match", vec![1.0, 0.0]),
                        candidate("exact-match", "exact match", vec![1.0, 0.0]),
                        candidate("bm25-match", "bm25 match", vec![1.0, 0.0]),
                    ],
                    graph_candidates: vec![candidate(
                        "graph-related",
                        "graph related",
                        vec![1.0, 0.0],
                    )],
                    graph_neighbors,
                    graph_seed_limit: 1,
                    context_limit: 2,
                    policy: RerankerPolicy::Never,
                    lexical_confidence: Some(1.0),
                    semantic_ambiguity: Some(0.0),
                    stack_warm: false,
                },
            )
            .await
            .unwrap();

        assert_eq!(
            result.stages.order,
            vec![
                RetrievalStage::Exact,
                RetrievalStage::Bm25,
                RetrievalStage::Dense,
                RetrievalStage::Graph,
                RetrievalStage::Reranker,
                RetrievalStage::Context,
            ]
        );
        assert_eq!(result.stages.exact_candidates, 1);
        assert_eq!(result.stages.bm25_candidates, 1);
        assert_eq!(result.stages.dense_candidates, 3);
        assert_eq!(result.stages.graph_expanded_candidates, 1);
        assert_eq!(result.stages.context_candidates, 2);
        assert_eq!(result.result.candidates.len(), 2);
        assert_eq!(result.result.candidates[0].id, "exact-match");
    }

    #[test]
    fn reranker_policy_selects_only_configured_triggers() {
        let policy = RerankerPolicy::Any {
            lexical_threshold: 0.4,
            ambiguity_threshold: 0.7,
        };
        assert!(policy.decide(Some(0.2), Some(0.1), false).selected);
        assert!(policy.decide(Some(0.8), Some(0.9), false).selected);
        assert!(policy.decide(Some(0.8), Some(0.1), true).selected);
        assert!(!policy.decide(Some(0.8), Some(0.1), false).selected);
    }

    #[test]
    fn reranker_candidate_limit_is_bounded() {
        let embedding_requests = Arc::new(Mutex::new(Vec::new()));
        let result = RetrievalPipeline::new(test_embedding_engine(embedding_requests), None, 101);
        assert!(result.is_err());
    }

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
