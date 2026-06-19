//! Relevance progression — lifecycle states for conversation graph nodes.
//!
//! Nodes transition through a lifecycle: candidate → selected → used →
//! validated → pinned. Nodes can also become stale, superseded, contradicted,
//! or discarded. The progression manager applies penalties and decides when
//! to promote or pin a node.
//!
//! State transitions:
//! ```text
//! candidate → selected → used → validated → pinned
//! selected → stale
//! used → contradicted → discarded
//! stale → superseded
//! ```

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::nodes::GraphNode;

// ---------------------------------------------------------------------------
// Node state
// ---------------------------------------------------------------------------

/// The lifecycle state of a conversation graph node.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum NodeState {
    /// A candidate node — not yet selected for retrieval.
    #[default]
    Candidate,
    /// Selected for inclusion in context.
    Selected,
    /// Used in a generated response.
    Used,
    /// Validated by a test or external confirmation.
    Validated,
    /// Pinned — always included in context (important decisions).
    Pinned,
    /// Stale — no longer current, penalized in retrieval.
    Stale,
    /// Superseded by a newer node.
    Superseded,
    /// Contradicted by another node — penalized in retrieval.
    Contradicted,
    /// Discarded — no longer considered.
    Discarded,
}

impl NodeState {
    /// Returns the string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Candidate => "candidate",
            Self::Selected => "selected",
            Self::Used => "used",
            Self::Validated => "validated",
            Self::Pinned => "pinned",
            Self::Stale => "stale",
            Self::Superseded => "superseded",
            Self::Contradicted => "contradicted",
            Self::Discarded => "discarded",
        }
    }

    /// Parses a node state from its string representation, returning None on
    /// unknown values.
    pub fn from_str_lossy(s: &str) -> Option<Self> {
        Some(match s {
            "candidate" => Self::Candidate,
            "selected" => Self::Selected,
            "used" => Self::Used,
            "validated" => Self::Validated,
            "pinned" => Self::Pinned,
            "stale" => Self::Stale,
            "superseded" => Self::Superseded,
            "contradicted" => Self::Contradicted,
            "discarded" => Self::Discarded,
            _ => return None,
        })
    }

    /// Returns true if this state is terminal (no further transitions).
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Pinned | Self::Discarded | Self::Superseded)
    }

    /// Returns true if this state should be penalized in retrieval.
    pub fn is_penalized(&self) -> bool {
        matches!(self, Self::Stale | Self::Contradicted | Self::Superseded)
    }
}

// ---------------------------------------------------------------------------
// Transition error
// ---------------------------------------------------------------------------

/// An error returned when an invalid state transition is attempted.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum TransitionError {
    /// The transition from `from` to `to` is not allowed.
    #[error("invalid transition: {from} -> {to}")]
    InvalidTransition { from: String, to: String },
    /// The node id was not found in the progression manager.
    #[error("node not found: {0}")]
    NodeNotFound(String),
}

// ---------------------------------------------------------------------------
// Progression manager
// ---------------------------------------------------------------------------

/// Manages the lifecycle states of conversation graph nodes.
///
/// Tracks the current state of each node and enforces valid transitions.
/// Applies penalties for stale and contradicted nodes, and decides when to
/// promote or pin a node.
#[derive(Debug, Clone, Default)]
pub struct ProgressionManager {
    states: HashMap<String, NodeState>,
    usage_counts: HashMap<String, u32>,
}

/// The number of uses after which a node is promoted to Validated.
const PROMOTION_THRESHOLD: u32 = 3;

impl ProgressionManager {
    /// Creates a new empty progression manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a node with an initial state (Candidate by default).
    pub fn register(&mut self, node_id: &str) {
        self.states.entry(node_id.to_string()).or_default();
        self.usage_counts.entry(node_id.to_string()).or_default();
    }

    /// Registers a node with a specific initial state.
    pub fn register_with_state(&mut self, node_id: &str, state: NodeState) {
        self.states.insert(node_id.to_string(), state);
        self.usage_counts.entry(node_id.to_string()).or_default();
    }

    /// Returns the current state of a node, or None if unregistered.
    pub fn state_of(&self, node_id: &str) -> Option<&NodeState> {
        self.states.get(node_id)
    }

    /// Returns the usage count of a node (0 if unregistered).
    pub fn usage_count(&self, node_id: &str) -> u32 {
        self.usage_counts.get(node_id).copied().unwrap_or(0)
    }

    /// Increments the usage count of a node and returns the new count.
    pub fn increment_usage(&mut self, node_id: &str) -> u32 {
        let count = self.usage_counts.entry(node_id.to_string()).or_insert(0);
        *count += 1;
        *count
    }

    /// Attempts to transition a node to a new state.
    ///
    /// Returns an error if the transition is invalid. Valid transitions:
    /// - candidate → selected
    /// - selected → used
    /// - used → validated
    /// - validated → pinned
    /// - selected → stale
    /// - used → contradicted
    /// - contradicted → discarded
    /// - stale → superseded
    /// - stale → selected (re-activation)
    /// - any → discarded (forced)
    pub fn transition_to(
        &mut self,
        node_id: &str,
        new_state: NodeState,
    ) -> Result<(), TransitionError> {
        let current = self
            .states
            .get(node_id)
            .cloned()
            .ok_or(TransitionError::NodeNotFound(node_id.to_string()))?;

        if !is_valid_transition(&current, &new_state) {
            return Err(TransitionError::InvalidTransition {
                from: current.as_str().to_string(),
                to: new_state.as_str().to_string(),
            });
        }

        self.states.insert(node_id.to_string(), new_state);
        Ok(())
    }

    /// Applies a stale penalty based on the age of the node in days.
    ///
    /// Returns a penalty in [0.0, 0.15] — older nodes receive a higher
    /// penalty, capped at 0.15 (the default `stale_penalty` weight).
    pub fn apply_stale_penalty(&self, _node: &GraphNode, age_days: u64) -> f64 {
        if age_days == 0 {
            return 0.0;
        }
        // Linear ramp: 0 at 0 days, 0.15 at 30+ days.
        let raw = (age_days as f64 / 30.0) * 0.15;
        raw.min(0.15)
    }

    /// Applies a contradiction penalty for a contradicted node.
    ///
    /// Returns the fixed contradiction penalty (0.30).
    pub fn apply_contradiction_penalty(&self, _node: &GraphNode) -> f64 {
        0.30
    }

    /// Returns true if a node should be promoted to Validated after N uses.
    ///
    /// A node is promoted when its usage count reaches the promotion threshold
    /// (3 by default) and it is currently in the Used state.
    pub fn should_promote(&self, node_id: &str, usage_count: u32) -> bool {
        let state = self.states.get(node_id);
        matches!(state, Some(NodeState::Used)) && usage_count >= PROMOTION_THRESHOLD
    }

    /// Returns true if a node should be pinned.
    ///
    /// A node is pinned when it is a pinnable type (Decision, Constraint,
    /// Summary, TestResult) and is currently in the Validated state.
    pub fn should_pin(&self, node: &GraphNode) -> bool {
        matches!(self.states.get(&node.id), Some(NodeState::Validated))
            && node.node_type.is_pinnable()
    }

    /// Returns the promotion threshold.
    pub fn promotion_threshold(&self) -> u32 {
        PROMOTION_THRESHOLD
    }
}

// ---------------------------------------------------------------------------
// Transition validation
// ---------------------------------------------------------------------------

/// Returns true if the transition from `from` to `to` is valid.
fn is_valid_transition(from: &NodeState, to: &NodeState) -> bool {
    use NodeState::*;
    match (from, to) {
        // No-op transition is always valid.
        (_, _) if from == to => true,
        // Forced discard from any state.
        (_, Discarded) => true,
        // Forward progression.
        (Candidate, Selected) => true,
        (Selected, Used) => true,
        (Used, Validated) => true,
        (Validated, Pinned) => true,
        // Stale / superseded.
        (Selected, Stale) => true,
        (Stale, Superseded) => true,
        (Stale, Selected) => true, // re-activation
        // Contradiction path.
        (Used, Contradicted) => true,
        // Allow re-selection from candidate.
        (Candidate, Candidate) => true,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::nodes::NodeType;

    fn make_node(id: &str, node_type: NodeType) -> GraphNode {
        GraphNode::new(id, "proj_1", "conv_1", node_type, "content")
    }

    #[test]
    fn node_state_default_is_candidate() {
        assert_eq!(NodeState::default(), NodeState::Candidate);
    }

    #[test]
    fn node_state_roundtrip() {
        let all = [
            NodeState::Candidate,
            NodeState::Selected,
            NodeState::Used,
            NodeState::Validated,
            NodeState::Pinned,
            NodeState::Stale,
            NodeState::Superseded,
            NodeState::Contradicted,
            NodeState::Discarded,
        ];
        for s in all {
            let str = s.as_str();
            assert_eq!(NodeState::from_str_lossy(str), Some(s.clone()));
        }
    }

    #[test]
    fn node_state_from_str_unknown_returns_none() {
        assert!(NodeState::from_str_lossy("unknown").is_none());
    }

    #[test]
    fn terminal_states() {
        assert!(NodeState::Pinned.is_terminal());
        assert!(NodeState::Discarded.is_terminal());
        assert!(NodeState::Superseded.is_terminal());
        assert!(!NodeState::Candidate.is_terminal());
        assert!(!NodeState::Used.is_terminal());
    }

    #[test]
    fn penalized_states() {
        assert!(NodeState::Stale.is_penalized());
        assert!(NodeState::Contradicted.is_penalized());
        assert!(NodeState::Superseded.is_penalized());
        assert!(!NodeState::Candidate.is_penalized());
        assert!(!NodeState::Validated.is_penalized());
    }

    #[test]
    fn register_sets_default_state() {
        let mut mgr = ProgressionManager::new();
        mgr.register("n1");
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Candidate));
        assert_eq!(mgr.usage_count("n1"), 0);
    }

    #[test]
    fn register_with_state() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Used);
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Used));
    }

    #[test]
    fn transition_candidate_to_selected() {
        let mut mgr = ProgressionManager::new();
        mgr.register("n1");
        assert!(mgr.transition_to("n1", NodeState::Selected).is_ok());
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Selected));
    }

    #[test]
    fn full_progression_path() {
        let mut mgr = ProgressionManager::new();
        mgr.register("n1");
        assert!(mgr.transition_to("n1", NodeState::Selected).is_ok());
        assert!(mgr.transition_to("n1", NodeState::Used).is_ok());
        assert!(mgr.transition_to("n1", NodeState::Validated).is_ok());
        assert!(mgr.transition_to("n1", NodeState::Pinned).is_ok());
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Pinned));
    }

    #[test]
    fn invalid_transition_returns_error() {
        let mut mgr = ProgressionManager::new();
        mgr.register("n1");
        let result = mgr.transition_to("n1", NodeState::Pinned);
        assert!(result.is_err());
        match result {
            Err(TransitionError::InvalidTransition { from, to }) => {
                assert_eq!(from, "candidate");
                assert_eq!(to, "pinned");
            }
            _ => panic!("expected InvalidTransition"),
        }
    }

    #[test]
    fn transition_unknown_node_returns_error() {
        let mut mgr = ProgressionManager::new();
        let result = mgr.transition_to("missing", NodeState::Selected);
        assert!(matches!(result, Err(TransitionError::NodeNotFound(_))));
    }

    #[test]
    fn selected_to_stale() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Selected);
        assert!(mgr.transition_to("n1", NodeState::Stale).is_ok());
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Stale));
    }

    #[test]
    fn stale_to_superseded() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Stale);
        assert!(mgr.transition_to("n1", NodeState::Superseded).is_ok());
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Superseded));
    }

    #[test]
    fn stale_reactivation_to_selected() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Stale);
        assert!(mgr.transition_to("n1", NodeState::Selected).is_ok());
    }

    #[test]
    fn used_to_contradicted_to_discarded() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Used);
        assert!(mgr.transition_to("n1", NodeState::Contradicted).is_ok());
        assert!(mgr.transition_to("n1", NodeState::Discarded).is_ok());
        assert_eq!(mgr.state_of("n1"), Some(&NodeState::Discarded));
    }

    #[test]
    fn forced_discard_from_any_state() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Candidate);
        assert!(mgr.transition_to("n1", NodeState::Discarded).is_ok());

        mgr.register_with_state("n2", NodeState::Used);
        assert!(mgr.transition_to("n2", NodeState::Discarded).is_ok());
    }

    #[test]
    fn noop_transition_is_valid() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Used);
        assert!(mgr.transition_to("n1", NodeState::Used).is_ok());
    }

    #[test]
    fn apply_stale_penalty_zero_for_fresh() {
        let mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::UserRequest);
        assert!((mgr.apply_stale_penalty(&node, 0) - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn apply_stale_penalty_increases_with_age() {
        let mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::UserRequest);
        let young = mgr.apply_stale_penalty(&node, 5);
        let old = mgr.apply_stale_penalty(&node, 30);
        assert!(young > 0.0);
        assert!(old > young);
    }

    #[test]
    fn apply_stale_penalty_capped_at_015() {
        let mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::UserRequest);
        let penalty = mgr.apply_stale_penalty(&node, 365);
        assert!((penalty - 0.15).abs() < f64::EPSILON);
    }

    #[test]
    fn apply_contradiction_penalty_returns_fixed() {
        let mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::UserRequest);
        assert!((mgr.apply_contradiction_penalty(&node) - 0.30).abs() < f64::EPSILON);
    }

    #[test]
    fn should_promote_after_threshold() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Used);
        assert!(!mgr.should_promote("n1", 2));
        assert!(mgr.should_promote("n1", 3));
        assert!(mgr.should_promote("n1", 10));
    }

    #[test]
    fn should_not_promote_if_not_used() {
        let mut mgr = ProgressionManager::new();
        mgr.register_with_state("n1", NodeState::Selected);
        assert!(!mgr.should_promote("n1", 5));
    }

    #[test]
    fn should_pin_validated_pinnable() {
        let mut mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::Decision);
        mgr.register_with_state("n1", NodeState::Validated);
        assert!(mgr.should_pin(&node));
    }

    #[test]
    fn should_not_pin_if_not_validated() {
        let mut mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::Decision);
        mgr.register_with_state("n1", NodeState::Used);
        assert!(!mgr.should_pin(&node));
    }

    #[test]
    fn should_not_pin_non_pinnable_type() {
        let mut mgr = ProgressionManager::new();
        let node = make_node("n1", NodeType::UserRequest);
        mgr.register_with_state("n1", NodeState::Validated);
        assert!(!mgr.should_pin(&node));
    }

    #[test]
    fn increment_usage_tracks_count() {
        let mut mgr = ProgressionManager::new();
        mgr.register("n1");
        assert_eq!(mgr.increment_usage("n1"), 1);
        assert_eq!(mgr.increment_usage("n1"), 2);
        assert_eq!(mgr.increment_usage("n1"), 3);
        assert_eq!(mgr.usage_count("n1"), 3);
    }

    #[test]
    fn promotion_threshold_is_three() {
        let mgr = ProgressionManager::new();
        assert_eq!(mgr.promotion_threshold(), 3);
    }
}
