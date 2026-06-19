//! Graph nodes — typed conversation turns and artifacts.
//!
//! Each node represents a single typed unit of a conversation: a user request,
//! an assistant answer, a tool call, a file reference, a decision, etc. Nodes
//! are the vertices of the conversation graph.
//!
//! Secrets are NEVER stored in `content_redacted` — the content must already
//! be sanitized (placeholders substituted) before a node is created.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Security label
// ---------------------------------------------------------------------------

/// The security classification of a node's content.
///
/// Determines whether a node may be retrieved and injected into context.
/// `Secret`-labeled nodes are excluded from retrieval entirely.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SecurityLabel {
    /// Publicly shareable content.
    Public,
    /// Internal project content — default for most nodes.
    #[default]
    Internal,
    /// Sensitive content — retrieved only with elevated trust.
    Sensitive,
    /// Secret content — never retrieved into context.
    Secret,
}

impl SecurityLabel {
    /// Returns true if this label excludes the node from retrieval.
    pub fn is_excluded_from_retrieval(&self) -> bool {
        matches!(self, Self::Secret)
    }

    /// Returns the string representation stored in SQLite.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Internal => "internal",
            Self::Sensitive => "sensitive",
            Self::Secret => "secret",
        }
    }

    /// Parses a security label from its string representation.
    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "public" => Self::Public,
            "sensitive" => Self::Sensitive,
            "secret" => Self::Secret,
            _ => Self::Internal,
        }
    }
}

// ---------------------------------------------------------------------------
// Node type
// ---------------------------------------------------------------------------

/// The type of a conversation graph node.
///
/// Each variant classifies what kind of conversation unit the node represents.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    /// A top-level conversation container.
    Conversation,
    /// A single turn (request + answer pair).
    Turn,
    /// A user's request or prompt.
    UserRequest,
    /// An assistant's answer or response.
    AssistantAnswer,
    /// A tool invocation by the assistant.
    ToolCall,
    /// The result returned by a tool.
    ToolResult,
    /// A reference to a file in the workspace.
    FileReference,
    /// A reference to a code symbol (function, class, etc.).
    CodeSymbol,
    /// An error that occurred during the conversation.
    Error,
    /// A command that was executed.
    Command,
    /// The result of a test run.
    TestResult,
    /// A decision made during the conversation.
    Decision,
    /// A constraint or rule that must be respected.
    Constraint,
    /// A reference to a secret placeholder (never the secret itself).
    SecretReference,
    /// A task being worked on.
    Task,
    /// A todo item.
    Todo,
    /// A summary of a conversation or segment.
    Summary,
}

impl NodeType {
    /// Returns the string representation stored in SQLite.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Conversation => "conversation",
            Self::Turn => "turn",
            Self::UserRequest => "user_request",
            Self::AssistantAnswer => "assistant_answer",
            Self::ToolCall => "tool_call",
            Self::ToolResult => "tool_result",
            Self::FileReference => "file_reference",
            Self::CodeSymbol => "code_symbol",
            Self::Error => "error",
            Self::Command => "command",
            Self::TestResult => "test_result",
            Self::Decision => "decision",
            Self::Constraint => "constraint",
            Self::SecretReference => "secret_reference",
            Self::Task => "task",
            Self::Todo => "todo",
            Self::Summary => "summary",
        }
    }

    /// Parses a node type from its string representation, returning None on
    /// unknown values.
    pub fn from_str_lossy(s: &str) -> Option<Self> {
        Some(match s {
            "conversation" => Self::Conversation,
            "turn" => Self::Turn,
            "user_request" => Self::UserRequest,
            "assistant_answer" => Self::AssistantAnswer,
            "tool_call" => Self::ToolCall,
            "tool_result" => Self::ToolResult,
            "file_reference" => Self::FileReference,
            "code_symbol" => Self::CodeSymbol,
            "error" => Self::Error,
            "command" => Self::Command,
            "test_result" => Self::TestResult,
            "decision" => Self::Decision,
            "constraint" => Self::Constraint,
            "secret_reference" => Self::SecretReference,
            "task" => Self::Task,
            "todo" => Self::Todo,
            "summary" => Self::Summary,
            _ => return None,
        })
    }

    /// Returns true if this node type represents a decision-like artifact
    /// that may be pinned across conversations.
    pub fn is_pinnable(&self) -> bool {
        matches!(
            self,
            Self::Decision | Self::Constraint | Self::Summary | Self::TestResult
        )
    }
}

// ---------------------------------------------------------------------------
// Graph node
// ---------------------------------------------------------------------------

/// A conversation graph node — a single typed turn or artifact.
///
/// `content_redacted` must already be sanitized (secrets replaced with
/// placeholders) before a node is created or persisted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    /// Unique identifier for this node.
    pub id: String,
    /// The project this node belongs to.
    pub project_id: String,
    /// The conversation this node is part of.
    pub conversation_id: String,
    /// The type of this node.
    pub node_type: NodeType,
    /// When the node was created (UTC).
    pub timestamp: DateTime<Utc>,
    /// The sanitized content (secrets replaced with placeholders).
    pub content_redacted: String,
    /// Hash of the original content for deduplication.
    pub content_hash: String,
    /// Optional embedding vector identifier for semantic search.
    pub embedding_id: Option<String>,
    /// The source that produced this node (e.g. "copilot", "mcp").
    pub source: String,
    /// Security classification of the content.
    pub security_label: SecurityLabel,
    /// Confidence score in [0.0, 1.0].
    pub confidence: f64,
    /// Arbitrary structured metadata (files, symbols, tags, etc.).
    pub metadata: serde_json::Value,
}

impl GraphNode {
    /// Creates a new node with sensible defaults.
    pub fn new(
        id: impl Into<String>,
        project_id: impl Into<String>,
        conversation_id: impl Into<String>,
        node_type: NodeType,
        content_redacted: impl Into<String>,
    ) -> Self {
        let content = content_redacted.into();
        let content_hash = hash_content(&content);
        Self {
            id: id.into(),
            project_id: project_id.into(),
            conversation_id: conversation_id.into(),
            node_type,
            timestamp: Utc::now(),
            content_redacted: content,
            content_hash,
            embedding_id: None,
            source: "copilot".to_string(),
            security_label: SecurityLabel::Internal,
            confidence: 0.5,
            metadata: serde_json::Value::Null,
        }
    }

    /// Returns true if this node is excluded from retrieval due to its
    /// security label.
    pub fn is_excluded_from_retrieval(&self) -> bool {
        self.security_label.is_excluded_from_retrieval()
    }

    /// Returns the list of file paths referenced in this node's metadata,
    /// if any are present under the `files` key.
    pub fn referenced_files(&self) -> Vec<String> {
        self.metadata
            .get("files")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Returns the list of code symbols referenced in this node's metadata,
    /// if any are present under the `symbols` key.
    pub fn referenced_symbols(&self) -> Vec<String> {
        self.metadata
            .get("symbols")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Computes a simple SHA-256 hash of content for deduplication.
///
/// Uses a hex digest of the first 16 bytes to keep hashes compact.
fn hash_content(content: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let result = hasher.finalize();
    // Use the full hex digest for uniqueness.
    let hex: String = result.iter().map(|b| format!("{b:02x}")).collect();
    hex
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_type_roundtrip_all_variants() {
        let all = [
            NodeType::Conversation,
            NodeType::Turn,
            NodeType::UserRequest,
            NodeType::AssistantAnswer,
            NodeType::ToolCall,
            NodeType::ToolResult,
            NodeType::FileReference,
            NodeType::CodeSymbol,
            NodeType::Error,
            NodeType::Command,
            NodeType::TestResult,
            NodeType::Decision,
            NodeType::Constraint,
            NodeType::SecretReference,
            NodeType::Task,
            NodeType::Todo,
            NodeType::Summary,
        ];
        for nt in all {
            let s = nt.as_str();
            assert_eq!(NodeType::from_str_lossy(s), Some(nt.clone()));
        }
    }

    #[test]
    fn node_type_from_str_unknown_returns_none() {
        assert!(NodeType::from_str_lossy("unknown_type").is_none());
        assert!(NodeType::from_str_lossy("").is_none());
    }

    #[test]
    fn node_type_is_pinnable() {
        assert!(NodeType::Decision.is_pinnable());
        assert!(NodeType::Constraint.is_pinnable());
        assert!(NodeType::Summary.is_pinnable());
        assert!(NodeType::TestResult.is_pinnable());
        assert!(!NodeType::UserRequest.is_pinnable());
        assert!(!NodeType::ToolCall.is_pinnable());
    }

    #[test]
    fn security_label_default_is_internal() {
        assert_eq!(SecurityLabel::default(), SecurityLabel::Internal);
    }

    #[test]
    fn security_label_excludes_only_secret() {
        assert!(!SecurityLabel::Public.is_excluded_from_retrieval());
        assert!(!SecurityLabel::Internal.is_excluded_from_retrieval());
        assert!(!SecurityLabel::Sensitive.is_excluded_from_retrieval());
        assert!(SecurityLabel::Secret.is_excluded_from_retrieval());
    }

    #[test]
    fn security_label_roundtrip() {
        for label in [
            SecurityLabel::Public,
            SecurityLabel::Internal,
            SecurityLabel::Sensitive,
            SecurityLabel::Secret,
        ] {
            let s = label.as_str();
            assert_eq!(SecurityLabel::from_str_lossy(s), label);
        }
    }

    #[test]
    fn security_label_from_str_unknown_defaults_internal() {
        assert_eq!(
            SecurityLabel::from_str_lossy("unknown"),
            SecurityLabel::Internal
        );
    }

    #[test]
    fn graph_node_new_sets_defaults() {
        let node = GraphNode::new(
            "n1",
            "proj_1",
            "conv_1",
            NodeType::UserRequest,
            "How do I fix the build?",
        );
        assert_eq!(node.id, "n1");
        assert_eq!(node.project_id, "proj_1");
        assert_eq!(node.conversation_id, "conv_1");
        assert_eq!(node.node_type, NodeType::UserRequest);
        assert_eq!(node.source, "copilot");
        assert_eq!(node.security_label, SecurityLabel::Internal);
        assert!((node.confidence - 0.5).abs() < f64::EPSILON);
        assert!(node.embedding_id.is_none());
        assert!(!node.content_hash.is_empty());
    }

    #[test]
    fn graph_node_content_hash_is_deterministic() {
        let n1 = GraphNode::new("n1", "p", "c", NodeType::UserRequest, "same content");
        let n2 = GraphNode::new("n2", "p", "c", NodeType::UserRequest, "same content");
        assert_eq!(n1.content_hash, n2.content_hash);

        let n3 = GraphNode::new("n3", "p", "c", NodeType::UserRequest, "different content");
        assert_ne!(n1.content_hash, n3.content_hash);
    }

    #[test]
    fn graph_node_referenced_files() {
        let mut node = GraphNode::new("n1", "p", "c", NodeType::FileReference, "content");
        node.metadata = serde_json::json!({
            "files": ["src/main.rs", "src/lib.rs"],
            "symbols": ["main", "foo"]
        });
        assert_eq!(
            node.referenced_files(),
            vec!["src/main.rs".to_string(), "src/lib.rs".to_string()]
        );
        assert_eq!(
            node.referenced_symbols(),
            vec!["main".to_string(), "foo".to_string()]
        );
    }

    #[test]
    fn graph_node_referenced_files_empty_when_no_metadata() {
        let node = GraphNode::new("n1", "p", "c", NodeType::UserRequest, "content");
        assert!(node.referenced_files().is_empty());
        assert!(node.referenced_symbols().is_empty());
    }

    #[test]
    fn graph_node_is_excluded_for_secret_label() {
        let mut node = GraphNode::new("n1", "p", "c", NodeType::SecretReference, "content");
        node.security_label = SecurityLabel::Secret;
        assert!(node.is_excluded_from_retrieval());

        node.security_label = SecurityLabel::Internal;
        assert!(!node.is_excluded_from_retrieval());
    }

    #[test]
    fn graph_node_serializes_to_json() {
        let node = GraphNode::new("n1", "proj", "conv", NodeType::Decision, "decided X");
        let json = serde_json::to_string(&node).unwrap();
        let parsed: GraphNode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "n1");
        assert_eq!(parsed.node_type, NodeType::Decision);
    }
}
