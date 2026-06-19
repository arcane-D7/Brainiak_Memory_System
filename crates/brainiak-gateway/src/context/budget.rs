//! Context budget manager — enforces token budgets deterministically.
//!
//! Every request has a budget. The compiler respects the budget by dropping
//! the lowest-priority items first when the budget is exceeded.
//!
//! Budget profiles:
//! - `Minimal` — fast interactions, small context
//! - `Default` — standard coding tasks
//! - `DeepDebug` — complex debugging, large context

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Budget types
// ---------------------------------------------------------------------------

/// The token budget for each context component.
///
/// All values are in tokens. The budget is enforced per-component —
/// rules, skills, memory, and files each have their own limit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextBudget {
    /// Maximum total context tokens (system prompt + injected context).
    pub max_context_tokens: u32,
    /// Maximum tokens for compiled rules (project rules, AGENTS.md, etc.).
    pub max_rules_tokens: u32,
    /// Maximum tokens for selected skills (SKILL.md content).
    pub max_skills_tokens: u32,
    /// Maximum tokens for memory injection (conversation history, facts).
    pub max_memory_tokens: u32,
    /// Maximum tokens for file context (open files, referenced snippets).
    pub max_files_tokens: u32,
}

impl Default for ContextBudget {
    fn default() -> Self {
        BudgetProfile::Default.to_budget()
    }
}

impl ContextBudget {
    /// Returns the total budget across all components.
    pub fn total(&self) -> u32 {
        self.max_rules_tokens
            .saturating_add(self.max_skills_tokens)
            .saturating_add(self.max_memory_tokens)
            .saturating_add(self.max_files_tokens)
    }
}

/// Budget profile — selects a preset budget for a given task type.
///
/// Serialized as `snake_case` in YAML/JSON (e.g. `minimal`, `default`, `deep_debug`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetProfile {
    /// Fast interactions — minimal context, small token budget.
    Minimal,
    /// Standard coding tasks — balanced context and budget.
    Default,
    /// Complex debugging — large context, generous budget.
    DeepDebug,
}

impl BudgetProfile {
    /// Converts this profile into a concrete [`ContextBudget`].
    pub fn to_budget(self) -> ContextBudget {
        match self {
            Self::Minimal => ContextBudget {
                max_context_tokens: 12_000,
                max_rules_tokens: 1_500,
                max_skills_tokens: 2_000,
                max_memory_tokens: 2_500,
                max_files_tokens: 4_000,
            },
            Self::Default => ContextBudget {
                max_context_tokens: 24_000,
                max_rules_tokens: 2_000,
                max_skills_tokens: 3_000,
                max_memory_tokens: 5_000,
                max_files_tokens: 8_000,
            },
            Self::DeepDebug => ContextBudget {
                max_context_tokens: 48_000,
                max_rules_tokens: 3_000,
                max_skills_tokens: 5_000,
                max_memory_tokens: 10_000,
                max_files_tokens: 20_000,
            },
        }
    }
}

/// A budget item — a piece of context with a token count and priority.
///
/// Higher priority values are kept first when the budget is enforced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetItem {
    /// Unique identifier for this item (e.g. section title or skill name).
    pub id: String,
    /// The content text of this item.
    pub content: String,
    /// Estimated token count for this item.
    pub token_count: u32,
    /// Priority — higher is kept first when budget is exceeded.
    pub priority: u32,
}

// ---------------------------------------------------------------------------
// Budget manager
// ---------------------------------------------------------------------------

/// Budget manager — enforces token budgets by dropping lowest-priority items.
///
/// The manager is stateless; it operates on a list of items and a max token
/// count. Items are sorted by priority (descending) and kept until the budget
/// is exhausted. Lowest-priority items that do not fit are dropped.
#[derive(Debug, Clone, Default)]
pub struct BudgetManager;

impl BudgetManager {
    /// Creates a new budget manager.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Enforces a token budget on a list of items.
    ///
    /// Items are sorted by priority (descending) and kept until the budget
    /// is exhausted. Lowest-priority items that do not fit are dropped.
    ///
    /// # Arguments
    ///
    /// * `items` - The budget items to filter
    /// * `max_tokens` - The maximum total tokens allowed
    ///
    /// # Returns
    ///
    /// A vector of items that fit within the budget, in priority order.
    pub fn enforce(&self, items: Vec<BudgetItem>, max_tokens: u32) -> Vec<BudgetItem> {
        let mut sorted = items;
        // Sort by priority descending — highest priority first.
        sorted.sort_by_key(|b| std::cmp::Reverse(b.priority));

        let mut total: u32 = 0;
        sorted
            .into_iter()
            .filter(|item| {
                if let Some(new_total) = total.checked_add(item.token_count)
                    && new_total <= max_tokens
                {
                    total = new_total;
                    return true;
                }
                false
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, tokens: u32, priority: u32) -> BudgetItem {
        BudgetItem {
            id: id.to_string(),
            content: format!("content-{id}"),
            token_count: tokens,
            priority,
        }
    }

    #[test]
    fn minimal_budget_has_correct_values() {
        let budget = BudgetProfile::Minimal.to_budget();
        assert_eq!(budget.max_context_tokens, 12_000);
        assert_eq!(budget.max_rules_tokens, 1_500);
        assert_eq!(budget.max_skills_tokens, 2_000);
        assert_eq!(budget.max_memory_tokens, 2_500);
        assert_eq!(budget.max_files_tokens, 4_000);
    }

    #[test]
    fn default_budget_has_correct_values() {
        let budget = BudgetProfile::Default.to_budget();
        assert_eq!(budget.max_context_tokens, 24_000);
        assert_eq!(budget.max_rules_tokens, 2_000);
        assert_eq!(budget.max_skills_tokens, 3_000);
        assert_eq!(budget.max_memory_tokens, 5_000);
        assert_eq!(budget.max_files_tokens, 8_000);
    }

    #[test]
    fn deep_debug_budget_has_correct_values() {
        let budget = BudgetProfile::DeepDebug.to_budget();
        assert_eq!(budget.max_context_tokens, 48_000);
        assert_eq!(budget.max_rules_tokens, 3_000);
        assert_eq!(budget.max_skills_tokens, 5_000);
        assert_eq!(budget.max_memory_tokens, 10_000);
        assert_eq!(budget.max_files_tokens, 20_000);
    }

    #[test]
    fn default_context_budget_uses_default_profile() {
        let budget = ContextBudget::default();
        let default = BudgetProfile::Default.to_budget();
        assert_eq!(budget.max_context_tokens, default.max_context_tokens);
        assert_eq!(budget.max_rules_tokens, default.max_rules_tokens);
    }

    #[test]
    fn total_sums_all_components() {
        let budget = BudgetProfile::Minimal.to_budget();
        assert_eq!(budget.total(), 1_500 + 2_000 + 2_500 + 4_000);
    }

    #[test]
    fn keeps_all_items_within_budget() {
        let manager = BudgetManager::new();
        let items = vec![item("a", 100, 10), item("b", 200, 20)];
        let result = manager.enforce(items, 1_000);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn drops_lowest_priority_first() {
        let manager = BudgetManager::new();
        let items = vec![item("low", 600, 10), item("high", 600, 20)];
        let result = manager.enforce(items, 1_000);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "high");
    }

    #[test]
    fn keeps_items_until_budget_exhausted() {
        let manager = BudgetManager::new();
        let items = vec![item("a", 300, 30), item("b", 300, 20), item("c", 300, 10)];
        let result = manager.enforce(items, 600);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].id, "a");
        assert_eq!(result[1].id, "b");
    }

    #[test]
    fn returns_empty_when_nothing_fits() {
        let manager = BudgetManager::new();
        let items = vec![item("big", 2_000, 10)];
        let result = manager.enforce(items, 1_000);
        assert!(result.is_empty());
    }

    #[test]
    fn handles_empty_items() {
        let manager = BudgetManager::new();
        let result = manager.enforce(vec![], 1_000);
        assert!(result.is_empty());
    }

    #[test]
    fn handles_zero_budget() {
        let manager = BudgetManager::new();
        let items = vec![item("a", 100, 10)];
        let result = manager.enforce(items, 0);
        assert!(result.is_empty());
    }

    #[test]
    fn budget_profile_serializes_as_snake_case() {
        let json = serde_json::to_string(&BudgetProfile::DeepDebug).unwrap();
        assert_eq!(json, "\"deep_debug\"");

        let profile: BudgetProfile = serde_json::from_str("\"minimal\"").unwrap();
        assert_eq!(profile, BudgetProfile::Minimal);
    }
}
