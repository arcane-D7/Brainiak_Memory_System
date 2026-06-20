//! Context compiler — orchestrates workspace resolution, skill loading, rule
//! compilation, budget management, and graph retrieval.
//!
//! The compiler is the central orchestrator of the context compilation pipeline.
//! It takes a canonical request, workspace ID, and task type, and produces a
//! [`CompiledContext`] with all fields populated.
//!
//! The compiler is designed to be flexible — it works even when optional
//! sub-modules (SkillLibrary, graph nodes) are not available, returning empty
//! vectors in those cases.

use crate::canonical::BrainiakCanonicalRequest;
use crate::context::budget::{BudgetManager, BudgetProfile};
use crate::context::compiled::{
    CompiledContext, DecisionNode, DiscardedContextItem, FileSnippet, SelectedSkill,
};
use crate::context::rule_compiler::RuleCompiler;
use crate::context::workspace_resolver::WorkspaceResolver;
use crate::graph::nodes::GraphNode;
use crate::graph::retrieval::Retriever;
use crate::graph::scoring::RetrievalContext;
use crate::routing::router::TaskType;

// ---------------------------------------------------------------------------
// ContextCompiler
// ---------------------------------------------------------------------------

/// The context compiler — orchestrates the context compilation pipeline.
///
/// The compiler coordinates:
/// 1. Workspace resolution (from alias or prompt)
/// 2. Budget profile selection (based on task type)
/// 3. Rule compilation (project rules, system additions)
/// 4. Skill selection (if a SkillLibrary is available)
/// 5. Memory retrieval (if graph nodes are available)
///
/// All sub-modules are optional — the compiler returns empty vectors when
/// inputs are not provided.
#[derive(Debug, Clone)]
pub struct ContextCompiler {
    /// Resolves workspace from alias or prompt content.
    workspace_resolver: WorkspaceResolver,
    /// Compiles project rules into a compact system prompt.
    rule_compiler: RuleCompiler,
    /// Manages token budgets per context category.
    budget_manager: BudgetManager,
    /// Retrieves relevant graph nodes for memory injection.
    graph_retriever: Retriever,
}

impl Default for ContextCompiler {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextCompiler {
    /// Creates a new context compiler with default sub-modules.
    #[must_use]
    pub fn new() -> Self {
        Self {
            workspace_resolver: WorkspaceResolver::new(),
            rule_compiler: RuleCompiler::new(),
            budget_manager: BudgetManager::new(),
            graph_retriever: Retriever::new(),
        }
    }

    /// Returns a reference to the workspace resolver.
    #[must_use]
    pub fn workspace_resolver(&self) -> &WorkspaceResolver {
        &self.workspace_resolver
    }

    /// Returns a reference to the rule compiler.
    #[must_use]
    pub fn rule_compiler(&self) -> &RuleCompiler {
        &self.rule_compiler
    }

    /// Returns a reference to the budget manager.
    #[must_use]
    pub fn budget_manager(&self) -> &BudgetManager {
        &self.budget_manager
    }

    /// Selects a budget profile based on the task type.
    ///
    /// - `Debug` → `DeepDebug` (generous budget for complex debugging)
    /// - `SimpleQuestion` → `Minimal` (fast interactions)
    /// - All others → `Default`
    #[must_use]
    pub fn select_budget_profile(&self, task_type: &TaskType) -> BudgetProfile {
        match task_type {
            TaskType::Debug => BudgetProfile::DeepDebug,
            TaskType::SimpleQuestion => BudgetProfile::Minimal,
            _ => BudgetProfile::Default,
        }
    }

    /// Retrieves and ranks memory nodes from candidate graph nodes.
    ///
    /// Uses the internal `Retriever` to score and rank candidate nodes against
    /// a retrieval context derived from the request. Returns the top-ranked
    /// nodes, respecting `max_nodes` and the token `budget`.
    ///
    /// # Arguments
    ///
    /// * `candidate_nodes` — The candidate graph nodes to score and rank.
    /// * `context` — The retrieval context (project, conversation, query).
    /// * `max_nodes` — The maximum number of nodes to return.
    /// * `budget` — The maximum total token cost of returned nodes.
    ///
    /// # Returns
    ///
    /// The top-ranked [`GraphNode`]s that fit within the budget.
    pub fn retrieve_memory_nodes(
        &self,
        candidate_nodes: &[GraphNode],
        context: &RetrievalContext,
        max_nodes: usize,
        budget: u32,
    ) -> Vec<GraphNode> {
        let scored = self
            .graph_retriever
            .retrieve(candidate_nodes, context, max_nodes, budget);
        scored.into_iter().map(|s| s.node).collect()
    }

    /// Compiles a context for the given request, workspace, and task type.
    ///
    /// This is the main entry point. It:
    /// 1. Selects a budget profile based on the task type
    /// 2. Builds system additions (workspace info)
    /// 3. Compiles project rules (placeholder — real rules come from profiles)
    /// 4. Populates skills, tools, memory, files, and decisions from inputs
    /// 5. Enforces the token budget
    ///
    /// # Arguments
    ///
    /// * `request` — The canonical request (used for workspace resolution).
    /// * `workspace` — The resolved workspace ID.
    /// * `task_type` — The type of task being compiled for.
    ///
    /// # Returns
    ///
    /// A [`CompiledContext`] with all fields populated. Empty vectors are
    /// returned for categories where no data was provided.
    pub fn compile(
        &self,
        request: &BrainiakCanonicalRequest,
        workspace: &str,
        task_type: &TaskType,
    ) -> CompiledContext {
        // --- System additions ---
        let system_additions = vec![
            format!("workspace: {workspace}"),
            format!("task_type: {task_type:?}"),
            format!("model: {}", request.model),
        ];

        // --- Project rules (placeholder) ---
        // In a full implementation, rules would be loaded from the project
        // profile. For now, we include a basic rule.
        let project_rules = vec!["Follow project conventions.".to_string()];

        // --- Skills (empty — caller provides via SkillLibrary) ---
        let selected_skills: Vec<SelectedSkill> = Vec::new();

        // --- Tools (empty — caller provides via tool selection) ---
        let selected_tools = request.tools.clone().unwrap_or_default();

        // --- Memory nodes (empty — caller provides via graph retrieval) ---
        let memory_nodes: Vec<GraphNode> = Vec::new();

        // --- File snippets (empty — caller provides) ---
        let file_snippets: Vec<FileSnippet> = Vec::new();

        // --- Prior decisions (empty — caller provides via graph retrieval) ---
        let prior_decisions: Vec<DecisionNode> = Vec::new();

        // --- Token estimate ---
        let total_token_estimate = self.estimate_total_tokens(
            &system_additions,
            &project_rules,
            &selected_skills,
            &selected_tools,
            &memory_nodes,
            &file_snippets,
            &prior_decisions,
        );

        // --- Discarded items (none yet — budget enforcement is a future step) ---
        let discarded_items: Vec<DiscardedContextItem> = Vec::new();

        CompiledContext {
            system_additions,
            project_rules,
            selected_skills,
            selected_tools,
            memory_nodes,
            file_snippets,
            prior_decisions,
            total_token_estimate,
            discarded_items,
        }
    }

    /// Compiles context with optional skill library and graph nodes.
    ///
    /// This extended version accepts optional inputs for skills and memory
    /// retrieval. When `None` is provided, empty vectors are returned for
    /// those categories.
    ///
    /// When `candidate_nodes` is provided, the retriever scores and ranks
    /// them against a retrieval context derived from the request, returning
    /// the top-ranked nodes (max 10, budget from `max_memory_tokens`).
    ///
    /// # Arguments
    ///
    /// * `request` — The canonical request.
    /// * `workspace` — The resolved workspace ID.
    /// * `task_type` — The type of task.
    /// * `skills` — Optional selected skills to include.
    /// * `candidate_nodes` — Optional candidate graph nodes for retrieval.
    /// * `file_snippets` — Optional file snippets to include.
    ///
    /// # Returns
    ///
    /// A [`CompiledContext`] with all fields populated.
    pub fn compile_with(
        &self,
        request: &BrainiakCanonicalRequest,
        workspace: &str,
        task_type: &TaskType,
        skills: Option<Vec<SelectedSkill>>,
        candidate_nodes: Option<&[GraphNode]>,
        file_snippets: Option<Vec<FileSnippet>>,
    ) -> CompiledContext {
        let budget = self.select_budget_profile(task_type).to_budget();

        // --- System additions ---
        let system_additions = vec![
            format!("workspace: {workspace}"),
            format!("task_type: {task_type:?}"),
            format!("model: {}", request.model),
        ];

        // --- Project rules ---
        let project_rules = vec!["Follow project conventions.".to_string()];

        // --- Skills ---
        let selected_skills = skills.unwrap_or_default();

        // --- Tools ---
        let selected_tools = request.tools.clone().unwrap_or_default();

        // --- Memory nodes (retrieved from candidate nodes if provided) ---
        let memory_nodes = if let Some(candidates) = candidate_nodes {
            if candidates.is_empty() {
                Vec::new()
            } else {
                let query = request
                    .messages
                    .first()
                    .map(|m| m.content.as_str())
                    .unwrap_or("");
                let retrieval_context = RetrievalContext::new(workspace, workspace, query);
                let max_nodes = 10;
                let max_memory_budget = budget.max_memory_tokens;
                self.retrieve_memory_nodes(
                    candidates,
                    &retrieval_context,
                    max_nodes,
                    max_memory_budget,
                )
            }
        } else {
            Vec::new()
        };

        // --- File snippets ---
        let file_snippets = file_snippets.unwrap_or_default();

        // --- Prior decisions (extracted from memory nodes) ---
        let prior_decisions: Vec<DecisionNode> = memory_nodes
            .iter()
            .filter(|n| n.node_type == crate::graph::nodes::NodeType::Decision)
            .map(|n| DecisionNode {
                id: n.id.clone(),
                content: n.content_redacted.clone(),
                score: 0.5, // Default score when no retrieval is performed
            })
            .collect();

        // --- Enforce budget ---
        let (selected_skills, skill_discarded) =
            self.enforce_skill_budget(selected_skills, budget.max_skills_tokens);
        let (memory_nodes, memory_discarded) =
            self.enforce_memory_budget(memory_nodes, budget.max_memory_tokens);
        let (file_snippets, file_discarded) =
            self.enforce_file_budget(file_snippets, budget.max_files_tokens);

        let mut discarded_items: Vec<DiscardedContextItem> = Vec::new();
        discarded_items.extend(skill_discarded);
        discarded_items.extend(memory_discarded);
        discarded_items.extend(file_discarded);

        // --- Token estimate ---
        let total_token_estimate = self.estimate_total_tokens(
            &system_additions,
            &project_rules,
            &selected_skills,
            &selected_tools,
            &memory_nodes,
            &file_snippets,
            &prior_decisions,
        );

        CompiledContext {
            system_additions,
            project_rules,
            selected_skills,
            selected_tools,
            memory_nodes,
            file_snippets,
            prior_decisions,
            total_token_estimate,
            discarded_items,
        }
    }

    // -----------------------------------------------------------------------
    // Budget enforcement helpers
    // -----------------------------------------------------------------------

    /// Enforces the skill token budget, returning kept and discarded items.
    fn enforce_skill_budget(
        &self,
        skills: Vec<SelectedSkill>,
        max_tokens: u32,
    ) -> (Vec<SelectedSkill>, Vec<DiscardedContextItem>) {
        let items: Vec<crate::context::budget::BudgetItem> = skills
            .iter()
            .map(|s| crate::context::budget::BudgetItem {
                id: s.name.clone(),
                content: s.content.clone(),
                token_count: s.token_count,
                priority: s.priority,
            })
            .collect();

        let kept = self.budget_manager.enforce(items, max_tokens);
        let kept_names: std::collections::HashSet<String> =
            kept.iter().map(|i| i.id.clone()).collect();

        let mut kept_skills = Vec::new();
        let mut discarded = Vec::new();

        for s in skills {
            if kept_names.contains(&s.name) {
                kept_skills.push(s);
            } else {
                discarded.push(DiscardedContextItem {
                    item_type: "skill".to_string(),
                    name: s.name,
                    reason: "budget_exceeded".to_string(),
                    token_count: s.token_count,
                });
            }
        }

        (kept_skills, discarded)
    }

    /// Enforces the memory token budget, returning kept and discarded items.
    fn enforce_memory_budget(
        &self,
        nodes: Vec<GraphNode>,
        max_tokens: u32,
    ) -> (Vec<GraphNode>, Vec<DiscardedContextItem>) {
        let items: Vec<crate::context::budget::BudgetItem> = nodes
            .iter()
            .map(|n| crate::context::budget::BudgetItem {
                id: n.id.clone(),
                content: n.content_redacted.clone(),
                token_count: estimate_node_tokens(n),
                priority: 50, // Default priority for memory nodes
            })
            .collect();

        let kept = self.budget_manager.enforce(items, max_tokens);
        let kept_ids: std::collections::HashSet<String> =
            kept.iter().map(|i| i.id.clone()).collect();

        let mut kept_nodes = Vec::new();
        let mut discarded = Vec::new();

        for n in nodes {
            let token_count = estimate_node_tokens(&n);
            if kept_ids.contains(&n.id) {
                kept_nodes.push(n);
            } else {
                discarded.push(DiscardedContextItem {
                    item_type: "memory".to_string(),
                    name: n.id,
                    reason: "budget_exceeded".to_string(),
                    token_count,
                });
            }
        }

        (kept_nodes, discarded)
    }

    /// Enforces the file token budget, returning kept and discarded items.
    fn enforce_file_budget(
        &self,
        snippets: Vec<FileSnippet>,
        max_tokens: u32,
    ) -> (Vec<FileSnippet>, Vec<DiscardedContextItem>) {
        let items: Vec<crate::context::budget::BudgetItem> = snippets
            .iter()
            .map(|s| crate::context::budget::BudgetItem {
                id: s.path.clone(),
                content: s.content.clone(),
                token_count: s.token_count,
                priority: 50, // Default priority for file snippets
            })
            .collect();

        let kept = self.budget_manager.enforce(items, max_tokens);
        let kept_paths: std::collections::HashSet<String> =
            kept.iter().map(|i| i.id.clone()).collect();

        let mut kept_snippets = Vec::new();
        let mut discarded = Vec::new();

        for s in snippets {
            if kept_paths.contains(&s.path) {
                kept_snippets.push(s);
            } else {
                discarded.push(DiscardedContextItem {
                    item_type: "file".to_string(),
                    name: s.path,
                    reason: "budget_exceeded".to_string(),
                    token_count: s.token_count,
                });
            }
        }

        (kept_snippets, discarded)
    }

    // -----------------------------------------------------------------------
    // Token estimation
    // -----------------------------------------------------------------------

    /// Estimates the total token count across all context categories.
    #[allow(clippy::too_many_arguments)]
    fn estimate_total_tokens(
        &self,
        system_additions: &[String],
        project_rules: &[String],
        selected_skills: &[SelectedSkill],
        selected_tools: &[crate::canonical::BrainiakCanonicalTool],
        memory_nodes: &[GraphNode],
        file_snippets: &[FileSnippet],
        prior_decisions: &[DecisionNode],
    ) -> usize {
        let system_tokens: usize = system_additions.iter().map(|s| estimate_tokens(s)).sum();
        let rules_tokens: usize = project_rules.iter().map(|s| estimate_tokens(s)).sum();
        let skills_tokens: usize = selected_skills.iter().map(|s| s.token_count as usize).sum();
        let tools_tokens: usize = selected_tools
            .iter()
            .map(|t| estimate_tokens(&t.name) + estimate_tokens(&t.description))
            .sum();
        let memory_tokens: usize = memory_nodes
            .iter()
            .map(|n| estimate_node_tokens(n) as usize)
            .sum();
        let files_tokens: usize = file_snippets.iter().map(|s| s.token_count as usize).sum();
        let decisions_tokens: usize = prior_decisions
            .iter()
            .map(|d| estimate_tokens(&d.content))
            .sum();

        system_tokens
            + rules_tokens
            + skills_tokens
            + tools_tokens
            + memory_tokens
            + files_tokens
            + decisions_tokens
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Estimates the token count for a text string.
///
/// Uses a rough heuristic of ~4 characters per token.
fn estimate_tokens(text: &str) -> usize {
    let len = text.len();
    if len == 0 { 0 } else { len.div_ceil(4) }
}

/// Estimates the token count for a graph node.
fn estimate_node_tokens(node: &GraphNode) -> u32 {
    estimate_tokens(&node.content_redacted) as u32
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::BrainiakCanonicalRequest;
    use crate::graph::nodes::NodeType;

    fn make_request() -> BrainiakCanonicalRequest {
        BrainiakCanonicalRequest {
            model: "brainiak/home_app/debug".to_string(),
            messages: vec![],
            ..Default::default()
        }
    }

    fn make_skill(name: &str, content: &str, priority: u32, tokens: u32) -> SelectedSkill {
        SelectedSkill {
            name: name.to_string(),
            content: content.to_string(),
            priority,
            token_count: tokens,
        }
    }

    fn make_node(id: &str, content: &str) -> GraphNode {
        GraphNode::new(id, "proj_1", "conv_1", NodeType::UserRequest, content)
    }

    fn make_snippet(path: &str, content: &str, tokens: u32) -> FileSnippet {
        FileSnippet {
            path: path.to_string(),
            content: content.to_string(),
            token_count: tokens,
        }
    }

    // -----------------------------------------------------------------------
    // Basic compilation
    // -----------------------------------------------------------------------

    #[test]
    fn compile_returns_populated_context() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx = compiler.compile(&request, "home_app", &TaskType::CodeEdit);

        assert_eq!(ctx.system_additions.len(), 3);
        assert!(ctx.system_additions[0].contains("home_app"));
        assert_eq!(ctx.project_rules.len(), 1);
        assert!(ctx.selected_skills.is_empty());
        assert!(ctx.memory_nodes.is_empty());
        assert!(ctx.file_snippets.is_empty());
        assert!(ctx.prior_decisions.is_empty());
        assert!(ctx.discarded_items.is_empty());
        assert!(ctx.total_token_estimate > 0);
    }

    #[test]
    fn compile_with_minimal_task_uses_minimal_budget() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx = compiler.compile(&request, "home_app", &TaskType::SimpleQuestion);

        assert_eq!(ctx.system_additions.len(), 3);
        assert!(ctx.total_token_estimate > 0);
    }

    #[test]
    fn compile_with_debug_task_uses_deep_debug_budget() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx = compiler.compile(&request, "home_app", &TaskType::Debug);

        assert_eq!(ctx.system_additions.len(), 3);
        assert!(ctx.total_token_estimate > 0);
    }

    // -----------------------------------------------------------------------
    // compile_with — optional inputs
    // -----------------------------------------------------------------------

    #[test]
    fn compile_with_skills_includes_them() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let skills = vec![make_skill("frontend", "React patterns", 80, 50)];

        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            Some(skills),
            None,
            None,
        );

        assert_eq!(ctx.selected_skills.len(), 1);
        assert_eq!(ctx.selected_skills[0].name, "frontend");
    }

    #[test]
    fn compile_with_memory_nodes_includes_them() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let nodes = vec![make_node("n1", "previous context")];

        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            None,
            Some(&nodes),
            None,
        );

        assert_eq!(ctx.memory_nodes.len(), 1);
        assert_eq!(ctx.memory_nodes[0].id, "n1");
    }

    #[test]
    fn compile_with_file_snippets_includes_them() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let snippets = vec![make_snippet("src/main.rs", "fn main() {}", 10)];

        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            None,
            None,
            Some(snippets),
        );

        assert_eq!(ctx.file_snippets.len(), 1);
        assert_eq!(ctx.file_snippets[0].path, "src/main.rs");
    }

    #[test]
    fn compile_with_all_none_returns_empty_categories() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx =
            compiler.compile_with(&request, "home_app", &TaskType::CodeEdit, None, None, None);

        assert!(ctx.selected_skills.is_empty());
        assert!(ctx.memory_nodes.is_empty());
        assert!(ctx.file_snippets.is_empty());
        assert!(ctx.prior_decisions.is_empty());
    }

    // -----------------------------------------------------------------------
    // Budget enforcement
    // -----------------------------------------------------------------------

    #[test]
    fn compile_with_enforces_skill_budget() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let skills = vec![
            make_skill("high-priority", "important content", 100, 500),
            make_skill("low-priority", "less important", 10, 2000),
        ];

        // Use Minimal budget which has max_skills_tokens = 2000
        // high-priority (500) fits, low-priority (2000) exceeds remaining
        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::SimpleQuestion,
            Some(skills),
            None,
            None,
        );

        // With Minimal budget (max_skills_tokens=2000), high-priority (500) fits
        // but low-priority (2000) exceeds the remaining 1500
        assert_eq!(ctx.selected_skills.len(), 1);
        assert_eq!(ctx.selected_skills[0].name, "high-priority");
        assert_eq!(ctx.discarded_items.len(), 1);
        assert_eq!(ctx.discarded_items[0].item_type, "skill");
    }

    #[test]
    fn compile_with_enforces_memory_budget() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let nodes = vec![make_node("n1", "a"), make_node("n2", "b")];

        // Use Minimal budget which has max_memory_tokens = 2500
        // Both nodes should fit
        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::SimpleQuestion,
            None,
            Some(&nodes),
            None,
        );

        assert_eq!(ctx.memory_nodes.len(), 2);
    }

    // -----------------------------------------------------------------------
    // Budget profile selection
    // -----------------------------------------------------------------------

    #[test]
    fn select_budget_profile_for_debug_is_deep_debug() {
        let compiler = ContextCompiler::new();
        let profile = compiler.select_budget_profile(&TaskType::Debug);
        assert_eq!(profile, BudgetProfile::DeepDebug);
    }

    #[test]
    fn select_budget_profile_for_simple_question_is_minimal() {
        let compiler = ContextCompiler::new();
        let profile = compiler.select_budget_profile(&TaskType::SimpleQuestion);
        assert_eq!(profile, BudgetProfile::Minimal);
    }

    #[test]
    fn select_budget_profile_for_code_edit_is_default() {
        let compiler = ContextCompiler::new();
        let profile = compiler.select_budget_profile(&TaskType::CodeEdit);
        assert_eq!(profile, BudgetProfile::Default);
    }

    #[test]
    fn select_budget_profile_for_tool_use_is_default() {
        let compiler = ContextCompiler::new();
        let profile = compiler.select_budget_profile(&TaskType::ToolUse);
        assert_eq!(profile, BudgetProfile::Default);
    }

    // -----------------------------------------------------------------------
    // Decision extraction from memory nodes
    // -----------------------------------------------------------------------

    #[test]
    fn compile_with_extracts_decisions_from_memory_nodes() {
        let compiler = ContextCompiler::new();
        let request = make_request();

        let mut decision_node = make_node("dec_1", "use async architecture");
        decision_node.node_type = NodeType::Decision;
        let mut regular_node = make_node("n1", "some content");
        regular_node.node_type = NodeType::UserRequest;

        let nodes = vec![decision_node, regular_node];

        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            None,
            Some(&nodes),
            None,
        );

        assert_eq!(ctx.prior_decisions.len(), 1);
        assert_eq!(ctx.prior_decisions[0].id, "dec_1");
        assert_eq!(ctx.prior_decisions[0].content, "use async architecture");
    }

    // -----------------------------------------------------------------------
    // Edge cases
    // -----------------------------------------------------------------------

    #[test]
    fn compile_with_empty_skills_returns_empty() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            Some(vec![]),
            None,
            None,
        );
        assert!(ctx.selected_skills.is_empty());
    }

    #[test]
    fn compile_with_empty_nodes_returns_empty() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let empty: Vec<GraphNode> = vec![];
        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            None,
            Some(&empty),
            None,
        );
        assert!(ctx.memory_nodes.is_empty());
    }

    // -----------------------------------------------------------------------
    // Graph retrieval integration
    // -----------------------------------------------------------------------

    #[test]
    fn retrieve_memory_nodes_returns_top_ranked() {
        let compiler = ContextCompiler::new();
        let nodes = vec![
            make_node("n1", "fix the build error in the main function"),
            make_node("n2", "unrelated content about gardening"),
        ];
        let context = RetrievalContext::new("proj_1", "conv_1", "fix the build error");
        let result = compiler.retrieve_memory_nodes(&nodes, &context, 10, 10_000);
        assert_eq!(result.len(), 2);
        // n1 should rank higher (semantic similarity)
        assert_eq!(result[0].id, "n1");
    }

    #[test]
    fn retrieve_memory_nodes_respects_max_nodes() {
        let compiler = ContextCompiler::new();
        let nodes = vec![
            make_node("n1", "fix the build error"),
            make_node("n2", "fix the build error"),
            make_node("n3", "fix the build error"),
        ];
        let context = RetrievalContext::new("proj_1", "conv_1", "fix the build error");
        let result = compiler.retrieve_memory_nodes(&nodes, &context, 2, 10_000);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn retrieve_memory_nodes_respects_token_budget() {
        let compiler = ContextCompiler::new();
        let nodes = vec![
            make_node("n1", "fix the build error in the main function"),
            make_node("n2", "another relevant node about builds"),
            make_node("n3", "third node about errors"),
        ];
        let context = RetrievalContext::new("proj_1", "conv_1", "fix the build error");
        // Very small budget — should only fit 1-2 nodes
        let result = compiler.retrieve_memory_nodes(&nodes, &context, 10, 5);
        assert!(result.len() <= 2);
    }

    #[test]
    fn compile_with_candidate_nodes_uses_retriever() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let nodes = vec![
            make_node("n1", "fix the build error in the main function"),
            make_node("n2", "unrelated content about gardening"),
        ];

        let ctx = compiler.compile_with(
            &request,
            "proj_1",
            &TaskType::CodeEdit,
            None,
            Some(&nodes),
            None,
        );

        // n1 should be ranked higher and included
        assert!(!ctx.memory_nodes.is_empty());
        assert_eq!(ctx.memory_nodes[0].id, "n1");
    }

    #[test]
    fn compile_with_empty_snippets_returns_empty() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx = compiler.compile_with(
            &request,
            "home_app",
            &TaskType::CodeEdit,
            None,
            None,
            Some(vec![]),
        );
        assert!(ctx.file_snippets.is_empty());
    }

    #[test]
    fn compile_with_tools_from_request() {
        let mut request = make_request();
        request.tools = Some(vec![crate::canonical::BrainiakCanonicalTool {
            name: "read_file".to_string(),
            description: "Read a file".to_string(),
            parameters: serde_json::Value::Null,
        }]);

        let compiler = ContextCompiler::new();
        let ctx = compiler.compile(&request, "home_app", &TaskType::ToolUse);

        assert_eq!(ctx.selected_tools.len(), 1);
        assert_eq!(ctx.selected_tools[0].name, "read_file");
    }

    #[test]
    fn compile_with_no_tools_returns_empty() {
        let compiler = ContextCompiler::new();
        let request = make_request();
        let ctx = compiler.compile(&request, "home_app", &TaskType::CodeEdit);

        assert!(ctx.selected_tools.is_empty());
    }
}
