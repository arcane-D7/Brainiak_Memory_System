//! Compiled context — the unified output of the context compilation pipeline.
//!
//! The [`CompiledContext`] struct aggregates all context items that will be
//! injected into the system prompt: system additions, project rules, selected
//! skills, tools, memory nodes, file snippets, and prior decisions. Items that
//! were discarded due to budget constraints are also recorded.

use serde::{Deserialize, Serialize};

use crate::canonical::BrainiakCanonicalTool;
use crate::graph::nodes::GraphNode;

// ---------------------------------------------------------------------------
// Sub-types
// ---------------------------------------------------------------------------

/// A skill selected for context injection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectedSkill {
    /// The skill name (e.g. "frontend-patterns").
    pub name: String,
    /// The skill content text (from SKILL.md).
    pub content: String,
    /// Priority — higher priority skills are kept first.
    pub priority: u32,
    /// Estimated token count for this skill's content.
    pub token_count: u32,
}

/// A file snippet included in context.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSnippet {
    /// The file path (relative or absolute).
    pub path: String,
    /// The file content snippet.
    pub content: String,
    /// Estimated token count for this snippet.
    pub token_count: u32,
}

/// A prior decision retrieved from the conversation graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionNode {
    /// The node ID in the conversation graph.
    pub id: String,
    /// The decision content text.
    pub content: String,
    /// The relevance score from retrieval.
    pub score: f64,
}

/// A context item that was discarded due to budget constraints.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscardedContextItem {
    /// The type of item that was discarded ("skill", "rule", "memory", "file").
    pub item_type: String,
    /// The name of the discarded item.
    pub name: String,
    /// The reason for discarding ("budget_exceeded", "low_priority").
    pub reason: String,
    /// The token count of the discarded item.
    pub token_count: u32,
}

// ---------------------------------------------------------------------------
// CompiledContext
// ---------------------------------------------------------------------------

/// The compiled context — the unified output of the ContextCompiler.
///
/// This struct aggregates all context items that will be injected into the
/// system prompt. Each category is stored as a separate vector so the
/// compiler can independently manage budgets per category.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompiledContext {
    /// System-level additions (e.g. workspace info, stack).
    pub system_additions: Vec<String>,
    /// Project rules (e.g. AGENTS.md, copilot-instructions.md).
    pub project_rules: Vec<String>,
    /// Selected skills with their content.
    pub selected_skills: Vec<SelectedSkill>,
    /// Selected tools for the request.
    pub selected_tools: Vec<BrainiakCanonicalTool>,
    /// Memory nodes retrieved from the conversation graph.
    pub memory_nodes: Vec<GraphNode>,
    /// File snippets included in context.
    pub file_snippets: Vec<FileSnippet>,
    /// Prior decisions retrieved from the conversation graph.
    pub prior_decisions: Vec<DecisionNode>,
    /// Total estimated token count across all items.
    pub total_token_estimate: usize,
    /// Items that were discarded due to budget constraints.
    pub discarded_items: Vec<DiscardedContextItem>,
    /// Budget profile selected for this request ("minimal" | "default" |
    /// "deep_debug"). Persisted as a training label (B-2).
    #[serde(default = "default_context_profile")]
    pub context_profile: String,
}

fn default_context_profile() -> String {
    "default".to_string()
}

impl CompiledContext {
    /// Returns the total number of items across all categories.
    #[must_use]
    pub fn total_items(&self) -> usize {
        self.system_additions.len()
            + self.project_rules.len()
            + self.selected_skills.len()
            + self.selected_tools.len()
            + self.memory_nodes.len()
            + self.file_snippets.len()
            + self.prior_decisions.len()
    }

    /// Returns true if the context is empty (no items at all).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.total_items() == 0
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_context_is_empty() {
        let ctx = CompiledContext::default();
        assert!(ctx.is_empty());
        assert_eq!(ctx.total_items(), 0);
    }

    #[test]
    fn total_items_counts_all_categories() {
        let ctx = CompiledContext {
            system_additions: vec!["workspace: home_app".to_string()],
            project_rules: vec!["rule 1".to_string()],
            selected_skills: vec![SelectedSkill {
                name: "frontend".to_string(),
                content: "some content".to_string(),
                priority: 80,
                token_count: 100,
            }],
            selected_tools: vec![BrainiakCanonicalTool {
                name: "read".to_string(),
                description: "Read files".to_string(),
                parameters: serde_json::Value::Null,
            }],
            memory_nodes: vec![],
            file_snippets: vec![],
            prior_decisions: vec![],
            total_token_estimate: 200,
            discarded_items: vec![],
            context_profile: "default".to_string(),
        };
        assert!(!ctx.is_empty());
        assert_eq!(ctx.total_items(), 4);
    }

    #[test]
    fn serialization_roundtrip() {
        let ctx = CompiledContext {
            system_additions: vec!["workspace: test".to_string()],
            project_rules: vec![],
            selected_skills: vec![SelectedSkill {
                name: "test-skill".to_string(),
                content: "test content".to_string(),
                priority: 50,
                token_count: 50,
            }],
            selected_tools: vec![],
            memory_nodes: vec![],
            file_snippets: vec![FileSnippet {
                path: "src/main.rs".to_string(),
                content: "fn main() {}".to_string(),
                token_count: 10,
            }],
            prior_decisions: vec![DecisionNode {
                id: "dec_1".to_string(),
                content: "use async".to_string(),
                score: 0.95,
            }],
            total_token_estimate: 60,
            discarded_items: vec![DiscardedContextItem {
                item_type: "skill".to_string(),
                name: "low-priority-skill".to_string(),
                reason: "budget_exceeded".to_string(),
                token_count: 500,
            }],
            context_profile: "deep_debug".to_string(),
        };

        let json = serde_json::to_string(&ctx).expect("serialize");
        let deserialized: CompiledContext = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(deserialized.system_additions.len(), 1);
        assert_eq!(deserialized.selected_skills.len(), 1);
        assert_eq!(deserialized.file_snippets.len(), 1);
        assert_eq!(deserialized.prior_decisions.len(), 1);
        assert_eq!(deserialized.discarded_items.len(), 1);
        assert_eq!(deserialized.total_token_estimate, 60);
    }

    #[test]
    fn selected_skill_fields() {
        let skill = SelectedSkill {
            name: "rust-patterns".to_string(),
            content: "Use Result for error handling.".to_string(),
            priority: 90,
            token_count: 50,
        };
        assert_eq!(skill.name, "rust-patterns");
        assert_eq!(skill.priority, 90);
    }

    #[test]
    fn file_snippet_fields() {
        let snippet = FileSnippet {
            path: "Cargo.toml".to_string(),
            content: "[package]\nname = \"test\"".to_string(),
            token_count: 10,
        };
        assert_eq!(snippet.path, "Cargo.toml");
    }

    #[test]
    fn decision_node_fields() {
        let node = DecisionNode {
            id: "dec_42".to_string(),
            content: "Use Tauri v2".to_string(),
            score: 0.88,
        };
        assert_eq!(node.id, "dec_42");
        assert!((node.score - 0.88).abs() < f64::EPSILON);
    }

    #[test]
    fn discarded_item_fields() {
        let item = DiscardedContextItem {
            item_type: "memory".to_string(),
            name: "old-context".to_string(),
            reason: "low_priority".to_string(),
            token_count: 300,
        };
        assert_eq!(item.item_type, "memory");
        assert_eq!(item.reason, "low_priority");
    }
}
