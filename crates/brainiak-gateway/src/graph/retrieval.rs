//! Retrieval — deterministic retrieval of conversation graph nodes.
//!
//! The retriever scores all candidate nodes against a retrieval context,
//! filters out security-excluded nodes, ranks by score, and respects a token
//! budget. Retrieval is fully auditable — each returned [`ScoredNode`] records
//! which features matched and why it was selected.

use super::nodes::GraphNode;
use super::scoring::{RetrievalContext, ScoredNode, Scorer, ScoringWeights};

// ---------------------------------------------------------------------------
// Retriever
// ---------------------------------------------------------------------------

/// The deterministic retriever — scores and ranks candidate nodes against a
/// retrieval context, respecting a maximum node count and token budget.
#[derive(Debug, Clone)]
pub struct Retriever {
    scorer: Scorer,
}

impl Default for Retriever {
    fn default() -> Self {
        Self::new()
    }
}

impl Retriever {
    /// Creates a new retriever with the default scoring weights.
    pub fn new() -> Self {
        Self {
            scorer: Scorer::new(),
        }
    }

    /// Creates a new retriever with custom scoring weights.
    pub fn with_weights(weights: ScoringWeights) -> Self {
        Self {
            scorer: Scorer::with_weights(weights),
        }
    }

    /// Returns a reference to the scorer used by this retriever.
    pub fn scorer(&self) -> &Scorer {
        &self.scorer
    }

    /// Retrieves the top-ranked nodes for the given query.
    ///
    /// - `nodes` — the candidate nodes to score and rank.
    /// - `context` — the retrieval context (project, conversation, query, etc.).
    /// - `max_nodes` — the maximum number of nodes to return.
    /// - `budget` — the maximum total token cost of returned nodes.
    ///
    /// Security-excluded nodes (Secret label) are filtered out before scoring.
    /// Nodes are ranked by score (descending) and kept until either `max_nodes`
    /// is reached or the token budget is exhausted.
    pub fn retrieve(
        &self,
        nodes: &[GraphNode],
        context: &RetrievalContext,
        max_nodes: usize,
        budget: u32,
    ) -> Vec<ScoredNode> {
        // 1. Filter out security-excluded nodes.
        let candidates: Vec<&GraphNode> = nodes
            .iter()
            .filter(|n| !n.is_excluded_from_retrieval())
            .collect();

        // 2. Score each candidate.
        let mut scored: Vec<ScoredNode> = candidates
            .iter()
            .map(|n| self.scorer.score_node(n, context))
            .collect();

        // 3. Rank by score descending (stable sort preserves insertion order
        //    for ties, which keeps older nodes first).
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // 4. Apply token budget — keep nodes until budget exhausted.
        let mut result = Vec::with_capacity(max_nodes);
        let mut remaining_budget = budget;
        for s in scored {
            if result.len() >= max_nodes {
                break;
            }
            if remaining_budget == 0 {
                break;
            }
            // Allow a node even if it slightly exceeds the remaining budget,
            // as long as we haven't added any nodes yet (avoid empty results
            // for a single large node).
            if s.token_cost > remaining_budget && !result.is_empty() {
                continue;
            }
            remaining_budget = remaining_budget.saturating_sub(s.token_cost);
            result.push(s);
        }

        result
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::nodes::{NodeType, SecurityLabel};

    fn make_node(id: &str, content: &str, project: &str) -> GraphNode {
        GraphNode::new(id, project, "conv_1", NodeType::UserRequest, content)
    }

    fn make_context() -> RetrievalContext {
        RetrievalContext::new("proj_1", "conv_1", "fix the build error")
    }

    #[test]
    fn retrieve_returns_scored_nodes() {
        let retriever = Retriever::new();
        let nodes = vec![
            make_node("n1", "fix the build error", "proj_1"),
            make_node("n2", "unrelated content", "proj_1"),
        ];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert_eq!(result.len(), 2);
        // n1 should rank higher (semantic similarity + same project).
        assert_eq!(result[0].node.id, "n1");
    }

    #[test]
    fn retrieve_respects_max_nodes() {
        let retriever = Retriever::new();
        let nodes = vec![
            make_node("n1", "fix the build error", "proj_1"),
            make_node("n2", "fix the build error", "proj_1"),
            make_node("n3", "fix the build error", "proj_1"),
        ];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 2, 10_000);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn retrieve_respects_token_budget() {
        let retriever = Retriever::new();
        let nodes = vec![
            make_node("n1", "fix the build error in the main function", "proj_1"),
            make_node("n2", "another relevant node about builds", "proj_1"),
            make_node("n3", "third node about errors", "proj_1"),
        ];
        let ctx = make_context();
        // Very small budget — should only fit 1-2 nodes.
        let result = retriever.retrieve(&nodes, &ctx, 10, 5);
        assert!(result.len() <= 2);
    }

    #[test]
    fn retrieve_filters_secret_nodes() {
        let retriever = Retriever::new();
        let mut secret_node = make_node("n1", "fix the build error", "proj_1");
        secret_node.security_label = SecurityLabel::Secret;
        let normal_node = make_node("n2", "fix the build error", "proj_1");
        let nodes = vec![secret_node, normal_node];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node.id, "n2");
    }

    #[test]
    fn retrieve_ranks_higher_score_first() {
        let retriever = Retriever::new();
        let low_node = make_node("n1", "unrelated", "proj_1");
        let mut high_node = make_node("n2", "fix the build error", "proj_1");
        high_node.node_type = NodeType::Decision; // pinnable -> bonus
        let nodes = vec![low_node, high_node];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert_eq!(result[0].node.id, "n2");
    }

    #[test]
    fn retrieve_empty_nodes_returns_empty() {
        let retriever = Retriever::new();
        let ctx = make_context();
        let result = retriever.retrieve(&[], &ctx, 10, 10_000);
        assert!(result.is_empty());
    }

    #[test]
    fn retrieve_all_filtered_returns_empty() {
        let retriever = Retriever::new();
        let mut n1 = make_node("n1", "content", "proj_1");
        n1.security_label = SecurityLabel::Secret;
        let mut n2 = make_node("n2", "content", "proj_1");
        n2.security_label = SecurityLabel::Secret;
        let ctx = make_context();
        let result = retriever.retrieve(&[n1, n2], &ctx, 10, 10_000);
        assert!(result.is_empty());
    }

    #[test]
    fn retrieve_returns_at_least_one_when_budget_allows() {
        let retriever = Retriever::new();
        let nodes = vec![make_node("n1", "fix the build error", "proj_1")];
        let ctx = make_context();
        // Budget large enough for one node.
        let result = retriever.retrieve(&nodes, &ctx, 10, 100);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn retrieve_with_custom_weights() {
        let weights = ScoringWeights {
            // de-emphasize same project
            same_project: 0.01,
            ..ScoringWeights::default()
        };
        let retriever = Retriever::with_weights(weights);
        let nodes = vec![make_node("n1", "fix the build error", "proj_1")];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert_eq!(result.len(), 1);
        // Score should be lower than default due to reduced same_project weight.
        let default_retriever = Retriever::new();
        let default_result = default_retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert!(result[0].score < default_result[0].score);
    }

    #[test]
    fn retrieve_scored_nodes_have_why_selected() {
        let retriever = Retriever::new();
        let nodes = vec![make_node("n1", "fix the build error", "proj_1")];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert!(!result[0].why_selected.is_empty());
    }

    #[test]
    fn retrieve_scored_nodes_have_matched_features() {
        let retriever = Retriever::new();
        let nodes = vec![make_node("n1", "fix the build error", "proj_1")];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 10_000);
        assert!(!result[0].matched_features.is_empty());
    }

    #[test]
    fn retrieve_zero_budget_returns_empty() {
        let retriever = Retriever::new();
        let nodes = vec![make_node("n1", "fix the build error", "proj_1")];
        let ctx = make_context();
        let result = retriever.retrieve(&nodes, &ctx, 10, 0);
        assert!(result.is_empty());
    }
}
