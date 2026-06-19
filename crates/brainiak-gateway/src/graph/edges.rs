//! Graph edges — typed relationships between conversation nodes.
//!
//! Edges connect nodes to express relationships such as "mentions file",
//! "caused error", "resolved by", "contradicts", etc. They are the edges of
//! the conversation graph and enable traversal during retrieval.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Edge type
// ---------------------------------------------------------------------------

/// The type of relationship between two conversation graph nodes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum EdgeType {
    /// The source node mentions a file referenced by the target node.
    MentionsFile,
    /// The source node mentions a code symbol referenced by the target node.
    MentionsSymbol,
    /// The source node caused the error described by the target node.
    CausedError,
    /// The source node was resolved by the target node (e.g. fix).
    ResolvedBy,
    /// The source node depends on the target node.
    DependsOn,
    /// The source node contradicts the target node.
    Contradicts,
    /// The source node supersedes (replaces) the target node.
    Supersedes,
    /// The source node is part of the same task as the target node.
    SameTaskAs,
    /// The source node is semantically similar to the target node.
    SimilarTo,
    /// The source node uses a secret placeholder defined by the target node.
    UsesSecretPlaceholder,
    /// The source node was validated by the target node (e.g. test).
    ValidatedBy,
}

impl EdgeType {
    /// Returns the string representation stored in SQLite.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MentionsFile => "mentions_file",
            Self::MentionsSymbol => "mentions_symbol",
            Self::CausedError => "caused_error",
            Self::ResolvedBy => "resolved_by",
            Self::DependsOn => "depends_on",
            Self::Contradicts => "contradicts",
            Self::Supersedes => "supersedes",
            Self::SameTaskAs => "same_task_as",
            Self::SimilarTo => "similar_to",
            Self::UsesSecretPlaceholder => "uses_secret_placeholder",
            Self::ValidatedBy => "validated_by",
        }
    }

    /// Parses an edge type from its string representation, returning None on
    /// unknown values.
    pub fn from_str_lossy(s: &str) -> Option<Self> {
        Some(match s {
            "mentions_file" => Self::MentionsFile,
            "mentions_symbol" => Self::MentionsSymbol,
            "caused_error" => Self::CausedError,
            "resolved_by" => Self::ResolvedBy,
            "depends_on" => Self::DependsOn,
            "contradicts" => Self::Contradicts,
            "supersedes" => Self::Supersedes,
            "same_task_as" => Self::SameTaskAs,
            "similar_to" => Self::SimilarTo,
            "uses_secret_placeholder" => Self::UsesSecretPlaceholder,
            "validated_by" => Self::ValidatedBy,
            _ => return None,
        })
    }

    /// Returns true if this edge type indicates a negative relationship
    /// (error, contradiction) that should penalize retrieval.
    pub fn is_negative(&self) -> bool {
        matches!(self, Self::CausedError | Self::Contradicts)
    }

    /// Returns true if this edge type indicates a positive validation
    /// relationship that should boost retrieval.
    pub fn is_validating(&self) -> bool {
        matches!(self, Self::ResolvedBy | Self::ValidatedBy)
    }
}

// ---------------------------------------------------------------------------
// Graph edge
// ---------------------------------------------------------------------------

/// A conversation graph edge — a typed relationship between two nodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    /// Unique identifier for this edge.
    pub id: String,
    /// The source node id.
    pub source_node_id: String,
    /// The target node id.
    pub target_node_id: String,
    /// The type of relationship.
    pub edge_type: EdgeType,
    /// Weight in [0.0, 1.0] — higher means stronger relationship.
    pub weight: f64,
    /// When the edge was created (UTC).
    pub created_at: DateTime<Utc>,
    /// Arbitrary structured metadata.
    pub metadata: serde_json::Value,
}

impl GraphEdge {
    /// Creates a new edge with sensible defaults.
    pub fn new(
        id: impl Into<String>,
        source_node_id: impl Into<String>,
        target_node_id: impl Into<String>,
        edge_type: EdgeType,
    ) -> Self {
        Self {
            id: id.into(),
            source_node_id: source_node_id.into(),
            target_node_id: target_node_id.into(),
            edge_type,
            weight: 1.0,
            created_at: Utc::now(),
            metadata: serde_json::Value::Null,
        }
    }

    /// Creates a new edge with a specific weight.
    pub fn with_weight(mut self, weight: f64) -> Self {
        self.weight = weight;
        self
    }

    /// Creates a new edge with specific metadata.
    pub fn with_metadata(mut self, metadata: serde_json::Value) -> Self {
        self.metadata = metadata;
        self
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_type_roundtrip_all_variants() {
        let all = [
            EdgeType::MentionsFile,
            EdgeType::MentionsSymbol,
            EdgeType::CausedError,
            EdgeType::ResolvedBy,
            EdgeType::DependsOn,
            EdgeType::Contradicts,
            EdgeType::Supersedes,
            EdgeType::SameTaskAs,
            EdgeType::SimilarTo,
            EdgeType::UsesSecretPlaceholder,
            EdgeType::ValidatedBy,
        ];
        for et in all {
            let s = et.as_str();
            assert_eq!(EdgeType::from_str_lossy(s), Some(et.clone()));
        }
    }

    #[test]
    fn edge_type_from_str_unknown_returns_none() {
        assert!(EdgeType::from_str_lossy("unknown_edge").is_none());
        assert!(EdgeType::from_str_lossy("").is_none());
    }

    #[test]
    fn edge_type_is_negative() {
        assert!(EdgeType::CausedError.is_negative());
        assert!(EdgeType::Contradicts.is_negative());
        assert!(!EdgeType::ResolvedBy.is_negative());
        assert!(!EdgeType::MentionsFile.is_negative());
    }

    #[test]
    fn edge_type_is_validating() {
        assert!(EdgeType::ResolvedBy.is_validating());
        assert!(EdgeType::ValidatedBy.is_validating());
        assert!(!EdgeType::Contradicts.is_validating());
        assert!(!EdgeType::DependsOn.is_validating());
    }

    #[test]
    fn graph_edge_new_sets_defaults() {
        let edge = GraphEdge::new("e1", "n1", "n2", EdgeType::MentionsFile);
        assert_eq!(edge.id, "e1");
        assert_eq!(edge.source_node_id, "n1");
        assert_eq!(edge.target_node_id, "n2");
        assert_eq!(edge.edge_type, EdgeType::MentionsFile);
        assert!((edge.weight - 1.0).abs() < f64::EPSILON);
        assert!(edge.metadata.is_null());
    }

    #[test]
    fn graph_edge_with_weight() {
        let edge = GraphEdge::new("e1", "n1", "n2", EdgeType::SimilarTo).with_weight(0.75);
        assert!((edge.weight - 0.75).abs() < f64::EPSILON);
    }

    #[test]
    fn graph_edge_with_metadata() {
        let edge = GraphEdge::new("e1", "n1", "n2", EdgeType::DependsOn)
            .with_metadata(serde_json::json!({"reason": "imports"}));
        assert_eq!(edge.metadata["reason"], "imports");
    }

    #[test]
    fn graph_edge_serializes_to_json() {
        let edge = GraphEdge::new("e1", "n1", "n2", EdgeType::Contradicts);
        let json = serde_json::to_string(&edge).unwrap();
        let parsed: GraphEdge = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "e1");
        assert_eq!(parsed.edge_type, EdgeType::Contradicts);
    }

    #[test]
    fn graph_edge_builder_chains() {
        let edge = GraphEdge::new("e1", "n1", "n2", EdgeType::ValidatedBy)
            .with_weight(0.9)
            .with_metadata(serde_json::json!({"test": "unit"}));
        assert!((edge.weight - 0.9).abs() < f64::EPSILON);
        assert_eq!(edge.metadata["test"], "unit");
    }
}
