//! Rule compiler — compiles a compact system prompt from project profile,
//! selected skills, and budget.
//!
//! The compiler assembles sections in priority order:
//!
//! ```text
//! 1. System base        (priority 100) — workspace + stack
//! 2. Current request    (priority  90) — task placeholder
//! 3. Project rules      (priority  80) — AGENTS.md, conventions
//! 4. Tool policy        (priority  70) — tool profile
//! 5. Selected skills    (priority  60) — SKILL.md content
//! 6. Relevant context   (priority  50) — context placeholder
//! ```
//!
//! When the budget is exceeded, the lowest-priority sections are dropped first.
//! Skills are also individually budgeted via `max_skills_tokens` before being
//! assembled into the skills section.

use serde::{Deserialize, Serialize};

use crate::context::budget::{BudgetItem, BudgetManager, ContextBudget};
use crate::context::profile::ProjectProfile;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Content of a loaded skill — name, text, priority, and token count.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillContent {
    /// The skill name.
    pub name: String,
    /// The skill content text (from SKILL.md).
    pub content: String,
    /// Priority — higher priority skills are kept first.
    pub priority: u32,
    /// Estimated token count for this skill's content.
    pub token_count: u32,
}

/// A section of the compiled rules.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSection {
    /// The section title (e.g. "System base", "Project rules").
    pub title: String,
    /// The section content text.
    pub content: String,
    /// Estimated token count for this section.
    pub token_count: u32,
}

/// The compiled rules — a compact system prompt with sections.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledRules {
    /// The full system prompt text (all sections joined).
    pub system_prompt: String,
    /// Total estimated tokens across all sections.
    pub total_tokens: u32,
    /// The individual sections that were kept after budget enforcement.
    pub sections: Vec<RuleSection>,
}

// ---------------------------------------------------------------------------
// Rule compiler
// ---------------------------------------------------------------------------

/// The rule compiler — assembles a compact system prompt from profile,
/// skills, and budget.
#[derive(Debug, Clone, Default)]
pub struct RuleCompiler;

impl RuleCompiler {
    /// Creates a new rule compiler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Compiles a compact system prompt from the project profile, selected
    /// skills, and budget.
    ///
    /// The compiler:
    /// 1. Enforces the skills budget (`max_skills_tokens`) on individual skills.
    /// 2. Builds sections in priority order.
    /// 3. Enforces the rules budget (`max_rules_tokens`) on sections.
    /// 4. Assembles the final system prompt from surviving sections.
    pub fn compile(
        &self,
        profile: &ProjectProfile,
        skills: &[SkillContent],
        budget: &ContextBudget,
    ) -> CompiledRules {
        let budget_manager = BudgetManager::new();

        // --- Step 1: Enforce skills budget ---
        let skill_items: Vec<BudgetItem> = skills
            .iter()
            .map(|s| BudgetItem {
                id: s.name.clone(),
                content: s.content.clone(),
                token_count: s.token_count,
                priority: s.priority,
            })
            .collect();
        let enforced_skills = budget_manager.enforce(skill_items, budget.max_skills_tokens);

        // --- Step 2: Build sections ---
        let mut sections = Vec::new();

        // 1. System base
        let system_base = format!(
            "You are an AI assistant operating in the '{}' workspace.\nStack: {}",
            profile.id,
            if profile.stack.is_empty() {
                "unspecified".to_string()
            } else {
                profile.stack.join(", ")
            }
        );
        sections.push(RuleSection {
            title: "System base".to_string(),
            content: system_base.clone(),
            token_count: estimate_tokens(&system_base),
        });

        // 2. Current request
        let current_request = "Awaiting user request.";
        sections.push(RuleSection {
            title: "Current request".to_string(),
            content: current_request.to_string(),
            token_count: estimate_tokens(current_request),
        });

        // 3. Project rules
        let rules_text = if profile.rules.is_empty() {
            "No project rules defined.".to_string()
        } else {
            profile.rules.join("\n")
        };
        sections.push(RuleSection {
            title: "Project rules".to_string(),
            content: rules_text.clone(),
            token_count: estimate_tokens(&rules_text),
        });

        // 4. Tool policy
        let tool_policy = if profile.tools.profile.is_empty() {
            "No tool profile configured.".to_string()
        } else {
            format!("Tool profile: {}", profile.tools.profile)
        };
        sections.push(RuleSection {
            title: "Tool policy".to_string(),
            content: tool_policy.clone(),
            token_count: estimate_tokens(&tool_policy),
        });

        // 5. Selected skills
        let skills_text = if enforced_skills.is_empty() {
            "No skills selected.".to_string()
        } else {
            enforced_skills
                .iter()
                .map(|s| format!("- {}: {}", s.id, s.content))
                .collect::<Vec<_>>()
                .join("\n")
        };
        sections.push(RuleSection {
            title: "Selected skills".to_string(),
            content: skills_text.clone(),
            token_count: estimate_tokens(&skills_text),
        });

        // 6. Relevant context
        let relevant_context = "Context will be injected based on the current task.";
        sections.push(RuleSection {
            title: "Relevant context".to_string(),
            content: relevant_context.to_string(),
            token_count: estimate_tokens(relevant_context),
        });

        // --- Step 3: Enforce rules budget on sections ---
        let section_items: Vec<BudgetItem> = sections
            .iter()
            .map(|s| BudgetItem {
                id: s.title.clone(),
                content: s.content.clone(),
                token_count: s.token_count,
                priority: section_priority(&s.title),
            })
            .collect();
        let enforced_sections = budget_manager.enforce(section_items, budget.max_rules_tokens);

        // --- Step 4: Assemble final output ---
        let final_sections: Vec<RuleSection> = enforced_sections
            .iter()
            .map(|item| RuleSection {
                title: item.id.clone(),
                content: item.content.clone(),
                token_count: item.token_count,
            })
            .collect();

        let system_prompt = final_sections
            .iter()
            .map(|s| format!("## {}\n{}", s.title, s.content))
            .collect::<Vec<_>>()
            .join("\n\n");

        let total_tokens: u32 = final_sections.iter().map(|s| s.token_count).sum();

        CompiledRules {
            system_prompt,
            total_tokens,
            sections: final_sections,
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Returns the priority for a section by title.
///
/// Higher priority sections are kept first when the budget is exceeded.
fn section_priority(title: &str) -> u32 {
    match title {
        "System base" => 100,
        "Current request" => 90,
        "Project rules" => 80,
        "Tool policy" => 70,
        "Selected skills" => 60,
        "Relevant context" => 50,
        _ => 0,
    }
}

/// Estimates the token count for a text string.
///
/// Uses a rough heuristic of ~4 characters per token.
fn estimate_tokens(text: &str) -> u32 {
    let len = text.len() as u32;
    if len == 0 { 0 } else { len.div_ceil(4) }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::budget::BudgetProfile;
    use crate::context::profile::{SkillFilter, ToolConfig};

    fn test_profile() -> ProjectProfile {
        ProjectProfile {
            id: "home_app".to_string(),
            root: "/projects/home_app".to_string(),
            stack: vec!["nextjs".to_string(), "react".to_string()],
            rules: vec!["AGENTS.md".to_string(), "CONVENTIONS.md".to_string()],
            skills: SkillFilter::default(),
            tools: ToolConfig {
                profile: "web-dev".to_string(),
            },
        }
    }

    fn test_skills() -> Vec<SkillContent> {
        vec![
            SkillContent {
                name: "frontend-patterns".to_string(),
                content: "Use functional components.".to_string(),
                priority: 80,
                token_count: 10,
            },
            SkillContent {
                name: "testing".to_string(),
                content: "Write tests first.".to_string(),
                priority: 70,
                token_count: 8,
            },
        ]
    }

    #[test]
    fn compiles_with_all_sections() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let skills = test_skills();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &skills, &budget);

        assert!(!result.system_prompt.is_empty());
        assert!(result.total_tokens > 0);
        assert!(result.sections.iter().any(|s| s.title == "System base"));
        assert!(result.sections.iter().any(|s| s.title == "Current request"));
        assert!(result.sections.iter().any(|s| s.title == "Project rules"));
        assert!(result.sections.iter().any(|s| s.title == "Tool policy"));
        assert!(result.sections.iter().any(|s| s.title == "Selected skills"));
        assert!(
            result
                .sections
                .iter()
                .any(|s| s.title == "Relevant context")
        );
    }

    #[test]
    fn includes_workspace_id_in_system_base() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        assert!(result.system_prompt.contains("home_app"));
    }

    #[test]
    fn includes_stack_in_system_base() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        assert!(result.system_prompt.contains("nextjs"));
        assert!(result.system_prompt.contains("react"));
    }

    #[test]
    fn includes_project_rules() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        assert!(result.system_prompt.contains("AGENTS.md"));
        assert!(result.system_prompt.contains("CONVENTIONS.md"));
    }

    #[test]
    fn includes_tool_policy() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        assert!(result.system_prompt.contains("web-dev"));
    }

    #[test]
    fn includes_selected_skills() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let skills = test_skills();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &skills, &budget);
        assert!(result.system_prompt.contains("frontend-patterns"));
        assert!(result.system_prompt.contains("functional components"));
    }

    #[test]
    fn drops_skills_exceeding_skills_budget() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let skills = vec![SkillContent {
            name: "huge-skill".to_string(),
            content: "x".repeat(1000),
            priority: 80,
            token_count: 5000, // exceeds max_skills_tokens (3000 for Default)
        }];
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &skills, &budget);
        // The huge skill should be dropped from the skills section.
        let skills_section = result
            .sections
            .iter()
            .find(|s| s.title == "Selected skills");
        if let Some(section) = skills_section {
            assert!(!section.content.contains("huge-skill"));
        }
    }

    #[test]
    fn drops_lowest_priority_sections_when_rules_budget_small() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Minimal.to_budget();
        let mut small_budget = budget;
        small_budget.max_rules_tokens = 30; // Very small — only system base fits
        let result = compiler.compile(&profile, &[], &small_budget);

        // System base (priority 100) should survive; relevant context (50) should be dropped.
        assert!(result.sections.iter().any(|s| s.title == "System base"));
        assert!(
            !result
                .sections
                .iter()
                .any(|s| s.title == "Relevant context")
        );
    }

    #[test]
    fn empty_profile_still_compiles() {
        let compiler = RuleCompiler::new();
        let profile = ProjectProfile {
            id: "empty".to_string(),
            root: String::new(),
            stack: vec![],
            rules: vec![],
            skills: SkillFilter::default(),
            tools: ToolConfig::default(),
        };
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        assert!(!result.system_prompt.is_empty());
        assert!(result.system_prompt.contains("empty"));
        assert!(result.system_prompt.contains("unspecified"));
    }

    #[test]
    fn total_tokens_matches_section_sum() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        let section_sum: u32 = result.sections.iter().map(|s| s.token_count).sum();
        assert_eq!(result.total_tokens, section_sum);
    }

    #[test]
    fn system_prompt_has_section_headers() {
        let compiler = RuleCompiler::new();
        let profile = test_profile();
        let budget = BudgetProfile::Default.to_budget();
        let result = compiler.compile(&profile, &[], &budget);
        assert!(result.system_prompt.contains("## System base"));
        assert!(result.system_prompt.contains("## Project rules"));
    }

    #[test]
    fn estimate_tokens_non_empty_returns_at_least_one() {
        assert!(estimate_tokens("ab") >= 1);
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
    }
}
