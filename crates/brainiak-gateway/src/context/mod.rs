//! Context compiler module — workspace resolution, profiles, skills, rules,
//! and budgets.
//!
//! This module implements the deterministic context compilation pipeline:
//!
//! ```text
//! model alias / prompt
//!   -> WorkspaceResolver   (which project?)
//!   -> ProfilesConfig       (project profile: stack, rules, skills, tools)
//!   -> SkillLibrary         (select + load relevant skills)
//!   -> RuleCompiler         (compact system prompt within budget)
//!   -> BudgetManager        (enforce token limits, drop lowest-priority)
//! ```
//!
//! Copilot stays clean — Brainiak injects minimal, relevant context.

pub mod budget;
pub mod compiled;
pub mod compiler;
pub mod profile;
pub mod rule_compiler;
pub mod skill_loader;
pub mod workspace_resolver;

pub use budget::{BudgetItem, BudgetManager, BudgetProfile, ContextBudget};
pub use compiled::{
    CompiledContext, DecisionNode, DiscardedContextItem, FileSnippet, SelectedSkill,
};
pub use compiler::ContextCompiler;
pub use profile::{ProfileError, ProfilesConfig, ProjectProfile, SkillFilter, ToolConfig};
pub use rule_compiler::{CompiledRules, RuleCompiler, RuleSection, SkillContent};
pub use skill_loader::{SkillError, SkillIndex, SkillIndexEntry, SkillLibrary};
pub use workspace_resolver::{WorkspaceError, WorkspaceResolver};
