//! Cross-conversation retrieval — retrieves nodes from other conversations of
//! the same project.
//!
//! Rules:
//! - Same project has high priority (boosted score).
//! - Same files/symbols increase score.
//! - Pinned decisions can cross conversations.
//! - Raw old chat does not enter wholesale — only selected/used/validated
//!   nodes are considered.
//! - Security-labeled nodes (Sensitive/Secret) are excluded.

use super::nodes::{GraphNode, NodeType, SecurityLabel};
use super::retrieval::Retriever;
use super::scoring::{RetrievalContext, ScoredNode, ScoringWeights};

// ---------------------------------------------------------------------------
// Cross-conversation retriever
// ---------------------------------------------------------------------------

/// Retrieves nodes from other conversations of the same project.
///
/// Unlike the standard [`Retriever`], this retriever only considers nodes that
/// are not from the current conversation, and only those in a "selected" or
/// better state (no raw wholesale chat import). Security-labeled nodes are
/// excluded entirely.
#[derive(Debug, Clone)]
pub struct CrossConversationRetriever {
    retriever: Retriever,
}

impl Default for CrossConversationRetriever {
    fn default() -> Self {
        Self::new()
    }
}

impl CrossConversationRetriever {
    /// Creates a new cross-conversation retriever with default weights.
    pub fn new() -> Self {
        Self {
            retriever: Retriever::new(),
        }
    }

    /// Creates a new cross-conversation retriever with custom weights.
    pub fn with_weights(weights: ScoringWeights) -> Self {
        Self {
            retriever: Retriever::with_weights(weights),
        }
    }

    /// Retrieves nodes from other conversations of the same project.
    ///
    /// - `project_id` — the current project.
    /// - `current_conversation_id` — the conversation to exclude.
    /// - `query` — the retrieval query.
    /// - `nodes` — all candidate nodes (will be filtered to same-project,
    ///   other-conversation, selected-state, non-security-labeled).
    /// - `max_nodes` — the maximum number of nodes to return.
    pub fn retrieve_cross_conversation(
        &self,
        project_id: &str,
        current_conversation_id: &str,
        query: &str,
        nodes: &[GraphNode],
        max_nodes: usize,
    ) -> Vec<ScoredNode> {
        // 1. Filter to same-project, other-conversation, eligible-state,
        //    non-security-labeled nodes.
        let candidates: Vec<GraphNode> = nodes
            .iter()
            .filter(|n| n.project_id == project_id)
            .filter(|n| n.conversation_id != current_conversation_id)
            .filter(|n| is_eligible_for_cross_conversation(n))
            .filter(|n| !n.is_excluded_from_retrieval())
            .filter(|n| n.security_label != SecurityLabel::Sensitive)
            .cloned()
            .collect();

        if candidates.is_empty() {
            return Vec::new();
        }

        // 2. Build a retrieval context scoped to the project.
        let context = RetrievalContext::new(project_id, current_conversation_id, query);

        // 3. Retrieve with a generous budget (cross-conversation nodes are
        //    pre-filtered to high-value candidates).
        let budget = 8_000;
        let mut scored = self
            .retriever
            .retrieve(&candidates, &context, max_nodes, budget);

        // 4. Boost pinned decisions — they are allowed to cross conversations.
        for s in &mut scored {
            if s.node.node_type.is_pinnable() {
                s.score += 0.10;
                if !s
                    .matched_features
                    .contains(&"cross_conversation_pinned".to_string())
                {
                    s.matched_features
                        .push("cross_conversation_pinned".to_string());
                }
                s.why_selected = format!("{}; cross-conversation pinned", s.why_selected);
            }
        }

        // 5. Re-sort after boosting.
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // 6. Truncate to max_nodes.
        scored.truncate(max_nodes);
        scored
    }
}

/// Returns true if a node is eligible for cross-conversation retrieval.
///
/// Only nodes that represent distilled knowledge (decisions, summaries,
/// constraints, test results, errors with resolutions) are eligible — raw
/// chat turns (user requests, tool calls) are excluded to prevent wholesale
/// import of old conversations.
fn is_eligible_for_cross_conversation(node: &GraphNode) -> bool {
    matches!(
        node.node_type,
        NodeType::Decision
            | NodeType::Constraint
            | NodeType::Summary
            | NodeType::TestResult
            | NodeType::Error
            | NodeType::Task
            | NodeType::Todo
            | NodeType::FileReference
            | NodeType::CodeSymbol
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::nodes::NodeType;

    fn make_node(
        id: &str,
        content: &str,
        project: &str,
        conversation: &str,
        node_type: NodeType,
    ) -> GraphNode {
        GraphNode::new(id, project, conversation, node_type, content)
    }

    #[test]
    fn retrieves_from_other_conversation_same_project() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "decided to use Rust",
                "proj_1",
                "conv_a",
                NodeType::Decision,
            ),
            make_node(
                "n2",
                "decided to use Rust",
                "proj_1",
                "conv_b",
                NodeType::Decision,
            ),
        ];
        let result =
            retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust decision", &nodes, 10);
        // Only n2 is from another conversation.
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].node.id, "n2");
    }

    #[test]
    fn excludes_current_conversation() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "decided to use Rust",
                "proj_1",
                "conv_a",
                NodeType::Decision,
            ),
            make_node(
                "n2",
                "decided to use Rust",
                "proj_1",
                "conv_a",
                NodeType::Summary,
            ),
        ];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 10);
        assert!(result.is_empty());
    }

    #[test]
    fn excludes_different_project() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "decided to use Rust",
                "proj_1",
                "conv_a",
                NodeType::Decision,
            ),
            make_node(
                "n2",
                "decided to use Rust",
                "proj_2",
                "conv_b",
                NodeType::Decision,
            ),
        ];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 10);
        // n2 is from proj_2 — excluded.
        assert!(result.is_empty());
    }

    #[test]
    fn excludes_raw_chat_turns() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "how do I fix the build",
                "proj_1",
                "conv_b",
                NodeType::UserRequest,
            ),
            make_node(
                "n2",
                "running cargo build",
                "proj_1",
                "conv_b",
                NodeType::ToolCall,
            ),
        ];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "build", &nodes, 10);
        // UserRequest and ToolCall are not eligible.
        assert!(result.is_empty());
    }

    #[test]
    fn includes_distilled_knowledge() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "decided to use Axum",
                "proj_1",
                "conv_b",
                NodeType::Decision,
            ),
            make_node(
                "n2",
                "summary of sprint",
                "proj_1",
                "conv_b",
                NodeType::Summary,
            ),
            make_node(
                "n3",
                "constraint: no unwrap",
                "proj_1",
                "conv_b",
                NodeType::Constraint,
            ),
            make_node(
                "n4",
                "test passed",
                "proj_1",
                "conv_b",
                NodeType::TestResult,
            ),
        ];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Axum", &nodes, 10);
        assert_eq!(result.len(), 4);
    }

    #[test]
    fn excludes_secret_labeled_nodes() {
        let retriever = CrossConversationRetriever::new();
        let mut node = make_node(
            "n1",
            "decided to use Rust",
            "proj_1",
            "conv_b",
            NodeType::Decision,
        );
        node.security_label = SecurityLabel::Secret;
        let nodes = vec![node];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 10);
        assert!(result.is_empty());
    }

    #[test]
    fn excludes_sensitive_labeled_nodes() {
        let retriever = CrossConversationRetriever::new();
        let mut node = make_node(
            "n1",
            "decided to use Rust",
            "proj_1",
            "conv_b",
            NodeType::Decision,
        );
        node.security_label = SecurityLabel::Sensitive;
        let nodes = vec![node];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 10);
        assert!(result.is_empty());
    }

    #[test]
    fn pinned_decisions_get_boost() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "decided to use Rust",
                "proj_1",
                "conv_b",
                NodeType::Decision,
            ),
            make_node(
                "n2",
                "file reference main",
                "proj_1",
                "conv_b",
                NodeType::FileReference,
            ),
        ];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 10);
        // Decision should rank first due to pinned boost.
        assert_eq!(result[0].node.id, "n1");
        assert!(
            result[0]
                .matched_features
                .contains(&"cross_conversation_pinned".to_string())
        );
    }

    #[test]
    fn respects_max_nodes() {
        let retriever = CrossConversationRetriever::new();
        let nodes: Vec<GraphNode> = (0..5)
            .map(|i| {
                make_node(
                    &format!("n{i}"),
                    "decided to use Rust",
                    "proj_1",
                    "conv_b",
                    NodeType::Decision,
                )
            })
            .collect();
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 2);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn empty_nodes_returns_empty() {
        let retriever = CrossConversationRetriever::new();
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &[], 10);
        assert!(result.is_empty());
    }

    #[test]
    fn no_eligible_nodes_returns_empty() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![make_node(
            "n1",
            "user question",
            "proj_1",
            "conv_b",
            NodeType::UserRequest,
        )];
        let result =
            retriever.retrieve_cross_conversation("proj_1", "conv_a", "question", &nodes, 10);
        assert!(result.is_empty());
    }

    #[test]
    fn results_are_sorted_by_score_descending() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![
            make_node(
                "n1",
                "decided to use Rust for the backend",
                "proj_1",
                "conv_b",
                NodeType::Decision,
            ),
            make_node(
                "n2",
                "decided to use Rust",
                "proj_1",
                "conv_c",
                NodeType::Decision,
            ),
        ];
        let result =
            retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust backend", &nodes, 10);
        // Both are decisions (pinned boost), but n1 has higher semantic similarity.
        assert!(result[0].score >= result[1].score);
    }

    #[test]
    fn custom_weights_used() {
        let weights = ScoringWeights {
            semantic_similarity: 0.01,
            ..ScoringWeights::default()
        };
        let retriever = CrossConversationRetriever::with_weights(weights);
        let nodes = vec![make_node(
            "n1",
            "decided to use Rust",
            "proj_1",
            "conv_b",
            NodeType::Decision,
        )];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "Rust", &nodes, 10);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn file_reference_eligible() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![make_node(
            "n1",
            "src/main.rs",
            "proj_1",
            "conv_b",
            NodeType::FileReference,
        )];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "main", &nodes, 10);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn code_symbol_eligible() {
        let retriever = CrossConversationRetriever::new();
        let nodes = vec![make_node(
            "n1",
            "function main",
            "proj_1",
            "conv_b",
            NodeType::CodeSymbol,
        )];
        let result = retriever.retrieve_cross_conversation("proj_1", "conv_a", "main", &nodes, 10);
        assert_eq!(result.len(), 1);
    }
}
