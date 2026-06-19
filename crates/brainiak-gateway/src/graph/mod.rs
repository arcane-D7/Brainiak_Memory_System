//! Conversation graph module — typed nodes, edges, deterministic retrieval,
//! relevance progression, and cross-conversation retrieval.
//!
//! Instead of re-sending linear conversation history, Brainiak saves
//! conversation turns as typed nodes connected by typed edges. This enables
//! deterministic retrieval of relevant context from current and past
//! conversations.
//!
//! ```text
//! Conversation turns
//!   -> GraphNode (typed: UserRequest, AssistantAnswer, Decision, ...)
//!   -> GraphEdge (typed: MentionsFile, CausedError, ResolvedBy, ...)
//!   -> Scorer (deterministic, auditable scoring)
//!   -> Retriever (rank + budget)
//!   -> ProgressionManager (lifecycle: candidate -> selected -> validated)
//!   -> CrossConversationRetriever (same-project, other-conversation)
//! ```
//!
//! Copilot stays clean — Brainiak injects only the relevant graph nodes.

pub mod cross_conversation;
pub mod edges;
pub mod nodes;
pub mod progression;
pub mod retrieval;
pub mod scoring;

pub use cross_conversation::CrossConversationRetriever;
pub use edges::{EdgeType, GraphEdge};
pub use nodes::{GraphNode, NodeType, SecurityLabel};
pub use progression::{NodeState, ProgressionManager, TransitionError};
pub use retrieval::Retriever;
pub use scoring::{RetrievalContext, ScoredNode, Scorer, ScoringWeights};
