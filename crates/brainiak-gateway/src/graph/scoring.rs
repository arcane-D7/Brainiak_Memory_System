//! Scoring — deterministic scoring of conversation graph nodes.
//!
//! Each candidate node is scored against a retrieval context using a fixed,
//! auditable formula. The score is a weighted sum of features minus penalties.
//! Every scored node records which features matched and why it was selected,
//! making retrieval fully auditable.
//!
//! Score formula:
//! ```text
//! score = semantic_similarity * 0.35
//!       + same_project       * 0.20
//!       + same_files         * 0.15
//!       + active_task        * 0.15
//!       + recency_decay      * 0.10
//!       + pinned_decision    * 0.05
//!       - stale_penalty
//!       - contradiction_penalty
//!       - security_penalty
//! ```

use serde::{Deserialize, Serialize};

use super::nodes::{GraphNode, SecurityLabel};

// ---------------------------------------------------------------------------
// Scoring weights
// ---------------------------------------------------------------------------

/// The weights used by the scorer. Each field corresponds to a feature in the
/// score formula. The defaults match the documented formula.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoringWeights {
    /// Weight for semantic similarity (0.35).
    pub semantic_similarity: f64,
    /// Weight for same-project match (0.20).
    pub same_project: f64,
    /// Weight for same-files match (0.15).
    pub same_files: f64,
    /// Weight for active-task match (0.15).
    pub active_task: f64,
    /// Weight for recency decay (0.10).
    pub recency_decay: f64,
    /// Weight for pinned decisions (0.05).
    pub pinned_decision: f64,
    /// Penalty for stale nodes (0.15).
    pub stale_penalty: f64,
    /// Penalty for contradicted nodes (0.30).
    pub contradiction_penalty: f64,
    /// Penalty for security-labeled nodes (0.50).
    pub security_penalty: f64,
}

impl Default for ScoringWeights {
    fn default() -> Self {
        Self {
            semantic_similarity: 0.35,
            same_project: 0.20,
            same_files: 0.15,
            active_task: 0.15,
            recency_decay: 0.10,
            pinned_decision: 0.05,
            stale_penalty: 0.15,
            contradiction_penalty: 0.30,
            security_penalty: 0.50,
        }
    }
}

impl ScoringWeights {
    /// Returns the sum of all positive feature weights (excluding penalties).
    pub fn positive_weight_sum(&self) -> f64 {
        self.semantic_similarity
            + self.same_project
            + self.same_files
            + self.active_task
            + self.recency_decay
            + self.pinned_decision
    }
}

// ---------------------------------------------------------------------------
// Scored node
// ---------------------------------------------------------------------------

/// A node with its computed score and an audit trail of why it was selected.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredNode {
    /// The scored graph node.
    pub node: GraphNode,
    /// The computed score (higher is better).
    pub score: f64,
    /// The list of features that matched (e.g. "same_project", "same_files").
    pub matched_features: Vec<String>,
    /// Human-readable explanation of why this node was selected.
    pub why_selected: String,
    /// Estimated token cost of including this node in context.
    pub token_cost: u32,
}

// ---------------------------------------------------------------------------
// Retrieval context
// ---------------------------------------------------------------------------

/// The context against which nodes are scored during retrieval.
#[derive(Debug, Clone)]
pub struct RetrievalContext {
    /// The project id of the current request.
    pub project_id: String,
    /// The conversation id of the current request.
    pub conversation_id: String,
    /// The query text (used for naive semantic similarity).
    pub query: String,
    /// Files referenced in the current request.
    pub referenced_files: Vec<String>,
    /// Symbols referenced in the current request.
    pub referenced_symbols: Vec<String>,
    /// The active task id, if any.
    pub active_task_id: Option<String>,
    /// The set of node ids that have been contradicted (penalized).
    pub contradicted_node_ids: Vec<String>,
    /// The set of node ids that are pinned decisions.
    pub pinned_node_ids: Vec<String>,
    /// The set of node ids that are stale.
    pub stale_node_ids: Vec<String>,
}

impl RetrievalContext {
    /// Creates a new retrieval context with the given project and conversation.
    pub fn new(
        project_id: impl Into<String>,
        conversation_id: impl Into<String>,
        query: impl Into<String>,
    ) -> Self {
        Self {
            project_id: project_id.into(),
            conversation_id: conversation_id.into(),
            query: query.into(),
            referenced_files: Vec::new(),
            referenced_symbols: Vec::new(),
            active_task_id: None,
            contradicted_node_ids: Vec::new(),
            pinned_node_ids: Vec::new(),
            stale_node_ids: Vec::new(),
        }
    }

    /// Returns true if the given node id is contradicted.
    pub fn is_contradicted(&self, node_id: &str) -> bool {
        self.contradicted_node_ids.iter().any(|n| n == node_id)
    }

    /// Returns true if the given node id is pinned.
    pub fn is_pinned(&self, node_id: &str) -> bool {
        self.pinned_node_ids.iter().any(|n| n == node_id)
    }

    /// Returns true if the given node id is stale.
    pub fn is_stale(&self, node_id: &str) -> bool {
        self.stale_node_ids.iter().any(|n| n == node_id)
    }
}

// ---------------------------------------------------------------------------
// Scorer
// ---------------------------------------------------------------------------

/// The deterministic scorer — computes a [`ScoredNode`] for a single node
/// against a retrieval context.
#[derive(Debug, Clone, Default)]
pub struct Scorer {
    weights: ScoringWeights,
}

impl Scorer {
    /// Creates a new scorer with the default weights.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new scorer with custom weights.
    pub fn with_weights(weights: ScoringWeights) -> Self {
        Self { weights }
    }

    /// Returns a reference to the weights used by this scorer.
    pub fn weights(&self) -> &ScoringWeights {
        &self.weights
    }

    /// Scores a single node against the given retrieval context.
    ///
    /// The score is computed using the documented formula. Each matched
    /// feature is recorded in `matched_features` and a human-readable
    /// explanation is generated in `why_selected`.
    pub fn score_node(&self, node: &GraphNode, context: &RetrievalContext) -> ScoredNode {
        let mut matched_features = Vec::new();
        let mut reasons: Vec<String> = Vec::new();
        let mut score: f64 = 0.0;
        let w = &self.weights;

        // 1. Semantic similarity — naive token overlap with the query.
        let sim = naive_semantic_similarity(&node.content_redacted, &context.query);
        if sim > 0.0 {
            score += sim * w.semantic_similarity;
            matched_features.push("semantic_similarity".to_string());
            reasons.push(format!("semantic similarity {sim:.2}"));
        }

        // 2. Same project.
        if node.project_id == context.project_id {
            score += w.same_project;
            matched_features.push("same_project".to_string());
            reasons.push("same project".to_string());
        }

        // 3. Same files.
        let node_files = node.referenced_files();
        let shared_files: Vec<_> = node_files
            .iter()
            .filter(|f| context.referenced_files.iter().any(|cf| cf == *f))
            .collect();
        if !shared_files.is_empty() {
            let file_ratio =
                shared_files.len() as f64 / context.referenced_files.len().max(1) as f64;
            score += file_ratio * w.same_files;
            matched_features.push("same_files".to_string());
            reasons.push(format!("{} shared file(s)", shared_files.len()));
        }

        // 4. Same symbols.
        let node_symbols = node.referenced_symbols();
        let shared_symbols: Vec<_> = node_symbols
            .iter()
            .filter(|s| context.referenced_symbols.iter().any(|cs| cs == *s))
            .collect();
        if !shared_symbols.is_empty() {
            // Symbols contribute to the same_files bucket (file-level context).
            let sym_ratio =
                shared_symbols.len() as f64 / context.referenced_symbols.len().max(1) as f64;
            score += sym_ratio * w.same_files * 0.5;
            if !matched_features.contains(&"same_files".to_string()) {
                matched_features.push("same_files".to_string());
            }
            reasons.push(format!("{} shared symbol(s)", shared_symbols.len()));
        }

        // 5. Active task.
        if let Some(task_id) = &context.active_task_id
            && node
                .metadata
                .get("task_id")
                .and_then(|v| v.as_str())
                .is_some_and(|t| t == task_id)
        {
            score += w.active_task;
            matched_features.push("active_task".to_string());
            reasons.push("active task".to_string());
        }

        // 6. Recency decay — newer nodes score higher.
        let age_days = (chrono::Utc::now() - node.timestamp).num_days().max(0) as f64;
        let recency = recency_decay(age_days);
        score += recency * w.recency_decay;
        if recency > 0.5 {
            matched_features.push("recency_decay".to_string());
            reasons.push(format!("recent ({age_days:.0}d old)"));
        }

        // 7. Pinned decision.
        if context.is_pinned(&node.id) || node.node_type.is_pinnable() {
            score += w.pinned_decision;
            matched_features.push("pinned_decision".to_string());
            reasons.push("pinned decision".to_string());
        }

        // --- Penalties ---

        // 8. Stale penalty.
        if context.is_stale(&node.id) {
            score -= w.stale_penalty;
            matched_features.push("stale_penalty".to_string());
            reasons.push("stale".to_string());
        }

        // 9. Contradiction penalty.
        if context.is_contradicted(&node.id) {
            score -= w.contradiction_penalty;
            matched_features.push("contradiction_penalty".to_string());
            reasons.push("contradicted".to_string());
        }

        // 10. Security penalty.
        if node.security_label == SecurityLabel::Sensitive {
            score -= w.security_penalty * 0.5;
            matched_features.push("security_penalty".to_string());
            reasons.push("sensitive label".to_string());
        } else if node.security_label == SecurityLabel::Secret {
            score -= w.security_penalty;
            matched_features.push("security_penalty".to_string());
            reasons.push("secret label".to_string());
        }

        let token_cost = estimate_token_cost(&node.content_redacted);
        let why_selected = if reasons.is_empty() {
            "no strong feature match".to_string()
        } else {
            reasons.join("; ")
        };

        ScoredNode {
            node: node.clone(),
            score,
            matched_features,
            why_selected,
            token_cost,
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Computes a naive semantic similarity in [0.0, 1.0] based on token overlap
/// (Jaccard index) between two strings. This is a deterministic fallback when
/// no embedding model is available.
fn naive_semantic_similarity(a: &str, b: &str) -> f64 {
    let tokens_a: std::collections::HashSet<&str> = tokenize(a);
    let tokens_b: std::collections::HashSet<&str> = tokenize(b);
    if tokens_a.is_empty() || tokens_b.is_empty() {
        return 0.0;
    }
    let intersection = tokens_a.intersection(&tokens_b).count() as f64;
    let union = tokens_a.union(&tokens_b).count() as f64;
    intersection / union
}

/// Tokenizes a string into lowercase word tokens, filtering out short tokens
/// and common stop words.
fn tokenize(s: &str) -> std::collections::HashSet<&str> {
    const STOP_WORDS: &[&str] = &[
        "the", "a", "an", "is", "are", "was", "were", "be", "been", "being", "to", "of", "in",
        "for", "on", "with", "at", "by", "from", "as", "it", "this", "that", "and", "or", "but",
        "if", "then", "how", "do", "i", "you", "we", "they", "he", "she",
    ];
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 2)
        .filter(|t| !STOP_WORDS.contains(t))
        .collect()
}

/// Computes a recency decay in [0.0, 1.0] for a given age in days.
///
/// Uses an exponential decay with a half-life of 14 days:
/// `decay = 0.5 ^ (age_days / 14)`.
fn recency_decay(age_days: f64) -> f64 {
    0.5_f64.powf(age_days / 14.0)
}

/// Estimates the token cost of a string using a rough heuristic
/// (~4 characters per token).
fn estimate_token_cost(s: &str) -> u32 {
    ((s.len() as f64) / 4.0).ceil() as u32
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::nodes::NodeType;

    fn make_node(id: &str, content: &str, project: &str) -> GraphNode {
        GraphNode::new(id, project, "conv_1", NodeType::UserRequest, content)
    }

    fn make_context() -> RetrievalContext {
        RetrievalContext::new("proj_1", "conv_1", "fix the build error in main")
    }

    #[test]
    fn default_weights_match_formula() {
        let w = ScoringWeights::default();
        assert!((w.semantic_similarity - 0.35).abs() < f64::EPSILON);
        assert!((w.same_project - 0.20).abs() < f64::EPSILON);
        assert!((w.same_files - 0.15).abs() < f64::EPSILON);
        assert!((w.active_task - 0.15).abs() < f64::EPSILON);
        assert!((w.recency_decay - 0.10).abs() < f64::EPSILON);
        assert!((w.pinned_decision - 0.05).abs() < f64::EPSILON);
        assert!((w.stale_penalty - 0.15).abs() < f64::EPSILON);
        assert!((w.contradiction_penalty - 0.30).abs() < f64::EPSILON);
        assert!((w.security_penalty - 0.50).abs() < f64::EPSILON);
    }

    #[test]
    fn same_project_boosts_score() {
        let scorer = Scorer::new();
        let node = make_node("n1", "unrelated content", "proj_1");
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"same_project".to_string())
        );
        assert!(scored.score > 0.0);
    }

    #[test]
    fn different_project_no_same_project_feature() {
        let scorer = Scorer::new();
        let node = make_node("n1", "unrelated content", "other_proj");
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            !scored
                .matched_features
                .contains(&"same_project".to_string())
        );
    }

    #[test]
    fn semantic_similarity_boosts_score() {
        let scorer = Scorer::new();
        let node = make_node("n1", "how do I fix the build error", "proj_1");
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"semantic_similarity".to_string())
        );
    }

    #[test]
    fn shared_files_boost_score() {
        let scorer = Scorer::new();
        let mut node = make_node("n1", "content", "proj_1");
        node.metadata = serde_json::json!({"files": ["src/main.rs"]});
        let mut ctx = make_context();
        ctx.referenced_files = vec!["src/main.rs".to_string()];
        let scored = scorer.score_node(&node, &ctx);
        assert!(scored.matched_features.contains(&"same_files".to_string()));
    }

    #[test]
    fn active_task_boosts_score() {
        let scorer = Scorer::new();
        let mut node = make_node("n1", "content", "proj_1");
        node.metadata = serde_json::json!({"task_id": "task_42"});
        let mut ctx = make_context();
        ctx.active_task_id = Some("task_42".to_string());
        let scored = scorer.score_node(&node, &ctx);
        assert!(scored.matched_features.contains(&"active_task".to_string()));
    }

    #[test]
    fn pinned_decision_boosts_score() {
        let scorer = Scorer::new();
        let node = make_node("n1", "content", "proj_1");
        let mut ctx = make_context();
        ctx.pinned_node_ids = vec!["n1".to_string()];
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"pinned_decision".to_string())
        );
    }

    #[test]
    fn stale_penalty_reduces_score() {
        let scorer = Scorer::new();
        let node = make_node("n1", "content", "proj_1");
        let mut ctx = make_context();
        ctx.stale_node_ids = vec!["n1".to_string()];
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"stale_penalty".to_string())
        );
        // Without stale, score would be same_project + recency. With stale, reduced.
        let ctx_clean = make_context();
        let scored_clean = scorer.score_node(&node, &ctx_clean);
        assert!(scored.score < scored_clean.score);
    }

    #[test]
    fn contradiction_penalty_reduces_score() {
        let scorer = Scorer::new();
        let node = make_node("n1", "content", "proj_1");
        let mut ctx = make_context();
        ctx.contradicted_node_ids = vec!["n1".to_string()];
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"contradiction_penalty".to_string())
        );
        let ctx_clean = make_context();
        let scored_clean = scorer.score_node(&node, &ctx_clean);
        assert!(scored.score < scored_clean.score);
    }

    #[test]
    fn secret_label_applies_full_security_penalty() {
        let scorer = Scorer::new();
        let mut node = make_node("n1", "content", "proj_1");
        node.security_label = SecurityLabel::Secret;
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"security_penalty".to_string())
        );
        assert!(scored.score < 0.0);
    }

    #[test]
    fn sensitive_label_applies_half_security_penalty() {
        let scorer = Scorer::new();
        let mut node = make_node("n1", "content", "proj_1");
        node.security_label = SecurityLabel::Sensitive;
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"security_penalty".to_string())
        );
    }

    #[test]
    fn why_selected_is_human_readable() {
        let scorer = Scorer::new();
        let node = make_node("n1", "fix the build error", "proj_1");
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(!scored.why_selected.is_empty());
    }

    #[test]
    fn token_cost_estimated_from_content() {
        let scorer = Scorer::new();
        let node = make_node("n1", "abcdefgh", "proj_1"); // 8 chars -> 2 tokens
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert_eq!(scored.token_cost, 2);
    }

    #[test]
    fn recency_decay_decreases_with_age() {
        let recent = recency_decay(0.0);
        let old = recency_decay(28.0);
        assert!(recent > old);
        assert!((recent - 1.0).abs() < f64::EPSILON);
        assert!(old < 0.5);
    }

    #[test]
    fn naive_semantic_similarity_zero_for_disjoint() {
        let sim = naive_semantic_similarity("apple banana", "cherry durian");
        assert!((sim - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn naive_semantic_similarity_one_for_identical() {
        let sim = naive_semantic_similarity("fix build error", "fix build error");
        assert!((sim - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn naive_semantic_similarity_partial_overlap() {
        let sim = naive_semantic_similarity("fix build error", "fix build test");
        assert!(sim > 0.0 && sim < 1.0);
    }

    #[test]
    fn custom_weights_used() {
        let weights = ScoringWeights {
            same_project: 0.99,
            ..ScoringWeights::default()
        };
        let scorer = Scorer::with_weights(weights);
        let node = make_node("n1", "unrelated", "proj_1");
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        // same_project alone should be ~0.99 (plus small recency)
        assert!(scored.score >= 0.99);
    }

    #[test]
    fn pinnable_node_type_gets_pinned_feature() {
        let scorer = Scorer::new();
        let node = GraphNode::new("n1", "proj_1", "conv_1", NodeType::Decision, "decided X");
        let ctx = make_context();
        let scored = scorer.score_node(&node, &ctx);
        assert!(
            scored
                .matched_features
                .contains(&"pinned_decision".to_string())
        );
    }

    #[test]
    fn positive_weight_sum_excludes_penalties() {
        let w = ScoringWeights::default();
        let sum = w.positive_weight_sum();
        assert!((sum - 1.0).abs() < f64::EPSILON);
    }
}
