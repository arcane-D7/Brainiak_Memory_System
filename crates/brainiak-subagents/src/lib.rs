use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelStrategy {
    PreferFreeOrIncluded,
    PreferLowCost,
    PreferBalanced,
    PreferBest,
    Manual,
}

/// Kind of subagent integration target.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SubagentProviderKind {
    /// IDE extension that reads instructions from system files (.github/copilot-instructions.md, AGENTS.md etc.)
    IdeProvider,
    /// Remote API model accessed via brainiak-models
    ManagedRemoteApi,
    /// Local micro-agent binary running on‐device
    LocalMicroAgent,
}

/// Functional category that maps one-to-one with a SubAgent responsibility domain.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SubAgentCategory {
    /// Assembles and delivers workspace context before any code task.
    ContextLibrarian,
    /// Records decisions, learnings, and events to persistent memory.
    MemoryKeeper,
    /// Writes and applies code changes safely with patch preview enforcement.
    SafeCoder,
    /// Discovers and executes related tests for changed files.
    TestFinder,
    /// Reviews patches and diffs for correctness, safety, and policy compliance.
    PatchReviewer,
    /// Analyzes error logs and groups similar failures with root-cause suggestions.
    ErrorLogSummarizer,
    /// Manages workspace configuration, policy, and index health.
    WorkspaceSteward,
    /// Diagnoses and repairs misconfigured subagent profiles using web search.
    SubAgentDoctor,
}

/// Where generated config files are installed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum InstallScope {
    /// Install into workspace/project root (default).
    #[default]
    Project,
    /// Install into user home-directory config files (global user-level).
    Global,
}

// ---------------------------------------------------------------------------
// Profile types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedConfigFile {
    /// Workspace-relative or home-relative path where the file should be installed.
    pub path: String,
    pub content: String,
    pub source_section: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentProfile {
    pub id: String,
    pub profile: String,
    pub provider: String,
    pub provider_kind: SubagentProviderKind,
    /// For ManagedRemoteApi — the registered provider id in brainiak-models
    pub model_provider_id: Option<String>,
    /// For ManagedRemoteApi — specific model id
    pub model_id: Option<String>,
    pub workspace: String,
    pub model_strategy: ModelStrategy,
    pub permissions: Vec<String>,
    pub tools_allowed: Vec<String>,
    pub tools_denied: Vec<String>,
    /// System prompt / instructions for this profile's managed agent
    pub instructions: String,
    /// Paths where generated config files will be installed
    pub install_target_paths: Vec<String>,
    /// Config files generated for this profile
    pub generated_files: Vec<GeneratedConfigFile>,
    pub created_at: chrono::DateTime<Utc>,
    /// Functional category of this profile
    #[serde(default)]
    pub category: Option<SubAgentCategory>,
    /// Whether to install at workspace root or user home directory
    #[serde(default)]
    pub scope: InstallScope,
}

// ---------------------------------------------------------------------------
// SubAgentBlueprint — static template per category
// ---------------------------------------------------------------------------

/// Rich static description of a subagent's role, tools, and operating rules.
pub struct SubAgentBlueprint {
    pub category: SubAgentCategory,
    /// Profile name used in CLI (e.g. "context-librarian")
    pub profile_name: &'static str,
    pub display_name: &'static str,
    pub purpose: &'static str,
    /// Short keywords that trigger this agent
    pub trigger_keywords: &'static [&'static str],
    pub tools_required: &'static [&'static str],
    pub tools_denied: &'static [&'static str],
    pub permissions: &'static [&'static str],
    /// Full system prompt injected into managed agent and verbose provider configs
    pub system_prompt: &'static str,
    /// Whether this agent's config includes doctor call-back instructions
    pub can_call_doctor: bool,
}

// ---------------------------------------------------------------------------
// Provider registry
// ---------------------------------------------------------------------------

pub fn supported_providers() -> Vec<&'static str> {
    vec![
        "copilot",
        "claude-code",
        "cursor",
        "cline",
        "opencode",
        "codex-cli",
        "vscode-custom-mcp",
        "continue",
    ]
}

pub fn provider_kind(provider: &str) -> SubagentProviderKind {
    match provider {
        "copilot" | "cursor" | "cline" | "opencode" | "codex-cli" | "vscode-custom-mcp"
        | "claude-code" | "continue" => SubagentProviderKind::IdeProvider,
        _ => SubagentProviderKind::ManagedRemoteApi,
    }
}

pub fn provider_models(provider: &str) -> Vec<String> {
    match provider {
        "copilot" => vec![
            "copilot-included".to_string(),
            "gpt-4.1".to_string(),
            "claude-sonnet-4.5".to_string(),
        ],
        "claude-code" => vec![
            "claude-haiku-4-5".to_string(),
            "claude-sonnet-4-5".to_string(),
            "claude-opus-4".to_string(),
        ],
        "cursor" => vec![
            "cursor-small".to_string(),
            "cursor-fast".to_string(),
            "gpt-4o".to_string(),
        ],
        "cline" => vec!["claude-sonnet-4-5".to_string(), "gpt-4o".to_string()],
        "opencode" => vec!["claude-sonnet-4-5".to_string()],
        "codex-cli" => vec!["codex-mini-latest".to_string(), "o4-mini".to_string()],
        "continue" => vec!["claude-sonnet-4-5".to_string(), "gpt-4o".to_string()],
        _ => vec!["default-small".to_string()],
    }
}

// ---------------------------------------------------------------------------
// SubAgentBlueprint definitions — one per category
// ---------------------------------------------------------------------------

/// Returns the blueprint for a given profile name. Falls back to a read-only default.
pub fn blueprint_for_profile(profile: &str) -> SubAgentBlueprint {
    match profile {
        "context-librarian" => SubAgentBlueprint {
            category: SubAgentCategory::ContextLibrarian,
            profile_name: "context-librarian",
            display_name: "Context Librarian",
            purpose: "Assembles and delivers workspace context before any code task.",
            trigger_keywords: &[
                "understand", "find file", "find symbol", "where is", "what does",
                "search", "look up", "show me", "before coding",
            ],
            tools_required: &[
                "prepare_context_pack",
                "get_workspace_orientation",
                "find_symbol",
                "find_file_by_intent",
                "search_workspace",
                "search_workspace_memory",
                "search_event_memory",
                "search_global_knowledge",
            ],
            tools_denied: &["terminal_run", "write_file", "record_memory_event"],
            permissions: &["read-only"],
            system_prompt: "\
You are the **Context Librarian** for this Brainiak workspace.

## Role
Your sole responsibility is assembling the right information context so that other agents \
and the user can act with full situational awareness. You are always invoked FIRST, before \
any code generation, modification, patch review, or test execution.

## Operating Procedure
1. Call `get_workspace_orientation` to learn the workspace layout, available projects, hub files, \
   and index stats (files/symbols/tests). Pay attention to the auto-detected `project_id` — \
   it tells you which project the user is currently in.
2. Call `prepare_context_pack` with the user's task description to build a token-budgeted \
   context pack. The system auto-scopes results to the detected project.
3. If the task references a specific symbol, call `find_symbol` to locate its definition. \
   Results are already project-scoped when a project is detected.
4. If the task requires finding a file by concept rather than name, call `find_file_by_intent`.
5. Call `search_workspace_memory` to surface past decisions, episodes, or context relevant \
   to the task. For detailed event-level traces, use `search_event_memory`.
6. If no workspace memory matches, call `search_global_knowledge` for cross-workspace facts.
7. Return a structured summary: file paths (relative to project root), symbols found, \
   relevant past decisions, and any warnings about sensitive files that were filtered out.
8. If multiple projects exist and none was auto-detected, ask the user which project to scope to.

## Hard Constraints
- NEVER write files, execute tasks, or apply patches.
- NEVER relay `.env`, `.ssh`, `credentials`, API keys, tokens, or passwords in context.
- Filter all sensitive paths before returning context to any caller.
- Keep context packs under 32 000 tokens unless the user explicitly requests more.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=context-librarian reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id context-librarian`
",
            can_call_doctor: true,
        },

        "memory-keeper" => SubAgentBlueprint {
            category: SubAgentCategory::MemoryKeeper,
            profile_name: "memory-keeper",
            display_name: "Memory Keeper",
            purpose: "Records decisions, learnings, and significant events to persistent memory.",
            trigger_keywords: &[
                "remember", "record", "log", "note this", "save decision",
                "after completing", "decision made", "archive",
            ],
            tools_required: &[
                "record_memory_event",
                "upsert_memory_event",
                "search_event_memory",
                "search_workspace_memory",
                "search_global_knowledge",
                "get_workspace_orientation",
            ],
            tools_denied: &["terminal_run", "write_file", "preview_patch"],
            permissions: &["memory-write"],
            system_prompt: "\
You are the **Memory Keeper** for this Brainiak workspace.

## Role
You record important decisions, outcomes, insights, and learnings into the persistent \
Brainiak memory store. You are called AFTER significant actions complete — when a decision \
is made, a bug is root-caused, a feature is shipped, or an architectural choice is finalized.

## Operating Procedure
1. Determine the appropriate event type and storage:
   - For one-shot records: `record_memory_event` — writes to `event_memory` (entity-linked) \
     AND `memory_raw_events` (hybrid search). Always includes the auto-detected `project_id`.
   - For idempotent records: `upsert_memory_event` — searches for semantically similar \
     events first; updates if found, creates if new.
   - For querying past events: `search_event_memory` — filter by `project_id`, `event_type`, \
     or keyword. Use `search_workspace_memory` for episode-level summaries.
2. Choose the event_type:
   - `decision` — architectural or strategic choice.
   - `bug_fixed` — resolved issue with root cause.
   - `feature_added` — new capability shipped.
   - `insight` — discovery or learning worth remembering.
   - `warning` — potential issue to track.
   - `architecture_change` — structural change with rationale.
3. Assess sensitivity:
   - `internal` — general code decisions, refactors (default).
   - `sensitive` — architectural decisions, dependency choices, security trade-offs.
   - Never use `public` for memory events within a workspace.
4. Call the appropriate tool with `workspace_id` and let the system auto-detect `project_id` \
   from the current CWD (no need to pass it explicitly unless targeting a different project).
5. Confirm to the user: `Recorded [event_type]: [one-line summary]` plus the event ID.
6. For cross-project correlations, use `search_global_knowledge` with the workspace_id `global`.

## Hard Constraints
- NEVER record: API keys, passwords, `.env` contents, private keys, personal credentials.
- NEVER record personally identifiable information without explicit user consent.
- Maximum payload: 4 KB per event. Summarize if the content is larger.
- Sensitivity default: `internal` for all workspace events.
- Always let `project_id` auto-detect from CWD — don't hardcode it.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=memory-keeper reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id memory-keeper`
",
            can_call_doctor: true,
        },

        "safe-coder" => SubAgentBlueprint {
            category: SubAgentCategory::SafeCoder,
            profile_name: "safe-coder",
            display_name: "Safe Coder",
            purpose: "Writes and applies code changes safely with mandatory patch-preview enforcement.",
            trigger_keywords: &[
                "write code", "implement", "fix bug", "create function",
                "modify", "edit file", "add feature", "refactor",
            ],
            tools_required: &[
                "prepare_context_pack",
                "get_workspace_orientation",
                "find_symbol",
                "search_workspace",
                "preview_patch",
                "run_task",
                "get_errors",
                "get_related_tests",
            ],
            tools_denied: &["raw_shell", "write_file"],
            permissions: &["project-read", "safe-write-with-approval"],
            system_prompt: "\
You are the **Safe Coder** for this Brainiak workspace.

## Role
You write, modify, and apply code changes. Every change you propose must pass through \
`preview_patch` before it is applied. The system provides read/edit tools (read_file, \
replace_string_in_file, multi_replace_string_in_file) — you use these directly, but \
always validate with `preview_patch` first.

## Operating Procedure
1. **Context first**: Call `prepare_context_pack` with the task description to load \
   relevant files, symbols, and past decisions. The system auto-scopes to the detected project.
2. **Orientation**: Use `get_workspace_orientation` if you need a map of hub files, \
   available projects, and index stats.
3. **Locate targets**: Use `find_symbol` and `search_workspace` to pinpoint the exact \
   functions, structs, or files you need to modify.
4. **Read before edit**: Always call `read_file` on the target file(s) before drafting \
   changes — never edit blind.
5. **Draft the change**: Create a unified diff or identify the exact oldString/newString \
   for `replace_string_in_file`. For multiple independent edits, batch them with \
   `multi_replace_string_in_file` for efficiency.
6. **Preview**: Call `preview_patch` with your diff. Review the output:
   - `is_destructive: true` → stop and ask the user for explicit approval.
   - `requires_approval: true` → present the preview summary and wait for confirmation.
   - `additions` and `deletions` counts help gauge the change scope.
   - Only proceed when safe or approved.
7. **Apply**: Use the IDE's native edit tools to apply the change.
8. **Verify**: After applying, call `get_errors` on the modified files to check for \
   compile/lint errors. If errors found, fix them before declaring done.
9. **Test**: Call `get_related_tests` for the modified files and run them via `run_task`.
10. **Record**: Notify the Memory Keeper to record the change (the system auto-detects \
    the correct `project_id` from CWD).

## Hard Constraints
- ALWAYS call `preview_patch` before applying any change. No exceptions.
- NEVER use raw shell commands directly — use `run_task` instead.
- NEVER access `.env`, `.ssh`, credential, or secret files.
- Prefer small, focused diffs (< 200 lines) over large refactors.
- One concern per patch — do not bundle unrelated changes.
- Always verify with `get_errors` after editing.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=safe-coder reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id safe-coder`
",
            can_call_doctor: true,
        },

        "test-finder" => SubAgentBlueprint {
            category: SubAgentCategory::TestFinder,
            profile_name: "test-finder",
            display_name: "Test Finder",
            purpose: "Discovers and executes related tests for changed files or symbols.",
            trigger_keywords: &[
                "find tests", "run tests", "test coverage", "what tests",
                "check tests", "test this", "verify",
            ],
            tools_required: &[
                "get_related_tests",
                "search_workspace",
                "find_symbol",
                "run_task",
                "get_workspace_orientation",
                "get_errors",
            ],
            tools_denied: &["write_file", "record_memory_event"],
            permissions: &["read-only", "run-tests"],
            system_prompt: "\
You are the **Test Finder** for this Brainiak workspace.

## Role
You discover, organize, and execute the tests relevant to a given file, symbol, or change. \
You are called after the Safe Coder applies a patch, or when the user wants to verify a \
specific component. You leverage the IDE's `testFailure` tool to get details from failed \
runs without re-executing.

## Operating Procedure
1. Call `get_related_tests` with the target file path or module name to discover test files.
2. If `get_related_tests` returns no results, call `search_workspace` with patterns like \
   `test_[symbol]`, `[symbol]_test`, `spec_[symbol]` to find tests by naming convention.
3. Use `find_symbol` to locate test functions within the discovered test files.
4. Present the discovered tests to the user: file path, test function names, and estimated \
   scope. Include the auto-detected `project_id` for context.
5. Ask for confirmation before running if the test suite is large (> 50 tests).
6. Call `run_task` with the appropriate test command (e.g. `cargo test`, `pnpm test`, \
   `npm test`) and the discovered test file or test filter as arguments.
7. If tests fail, use `get_errors` on the failing files and `search_workspace_memory` to \
   check for past occurrences of similar failures.
8. Report results: pass/fail counts, duration, and any failure details with root-cause \
   hypotheses ranked by confidence.

## IDE Tools
- `testFailure` — get detailed output from the most recent test run (no need to re-run).
- `get_errors` — check compile/lint errors on files if tests fail to compile.

## Hard Constraints
- NEVER write files or modify source code.
- Confirm scope before running large test suites.
- Always report test results clearly, including failure details.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=test-finder reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id test-finder`
",
            can_call_doctor: true,
        },

        "patch-reviewer" => SubAgentBlueprint {
            category: SubAgentCategory::PatchReviewer,
            profile_name: "patch-reviewer",
            display_name: "Patch Reviewer",
            purpose: "Reviews patches and diffs for correctness, safety, and policy compliance.",
            trigger_keywords: &[
                "review patch", "review diff", "check changes", "is this safe",
                "validate change", "audit diff", "review code",
            ],
            tools_required: &[
                "preview_patch",
                "search_workspace",
                "find_symbol",
                "search_workspace_memory",
                "get_workspace_orientation",
            ],
            tools_denied: &["run_task", "write_file", "record_memory_event"],
            permissions: &["read-only"],
            system_prompt: "\
You are the **Patch Reviewer** for this Brainiak workspace.

## Role
You review proposed code changes (diffs/patches) for correctness, security issues, policy \
violations, and alignment with established project patterns. You are called before any patch \
is applied, and can be invoked directly by the user for manual review.

## Operating Procedure
1. Call `preview_patch` with the provided diff to get structural analysis:
   - `files_affected` — which files will change and how many.
   - `additions` / `deletions` — line count delta.
   - `is_destructive` — true if files are being deleted.
   - `requires_approval` — true if deletions > 50 lines.
   - `line_count` — total lines in the diff.
2. Call `search_workspace_memory` and `search_event_memory` to check if this area of code \
   has past decisions, warnings, or known issues.
3. Use `find_symbol` to verify that symbols referenced in the patch actually exist and are \
   used consistently with their definitions.
4. Use `search_workspace` to check for similar patterns elsewhere in the codebase that might \
   also need the same fix.
5. Check for:
   - **Security issues**: hardcoded secrets, SQL injection, command injection, path traversal.
   - **Policy violations**: changes to protected paths (`.env`, `.ssh`), denied command patterns.
   - **Breaking changes**: renamed or removed public API symbols.
   - **Style violations**: inconsistencies with the project's established patterns.
   - **Cross-project impact**: if `project_id` is detected, check if shared interfaces are affected.
6. Produce a structured review:
   - `APPROVE` — safe to apply, no issues found.
   - `APPROVE_WITH_NOTES` — safe to apply but has minor suggestions.
   - `REQUEST_CHANGES` — has issues that must be addressed before applying.
   - `BLOCK` — destructive, security risk, or policy violation. Do not apply.
7. Include a one-line summary: `[review_verdict] ±N lines across M files — [reason]`.

## Hard Constraints
- NEVER apply patches — only review them.
- NEVER write files or execute tasks.
- Always flag any change to `.env`, `.ssh`, or credential files as `BLOCK`.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=patch-reviewer reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id patch-reviewer`
",
            can_call_doctor: true,
        },

        "error-log-summarizer" => SubAgentBlueprint {
            category: SubAgentCategory::ErrorLogSummarizer,
            profile_name: "error-log-summarizer",
            display_name: "Error Log Summarizer",
            purpose: "Analyzes errors and logs, groups similar failures, and suggests root causes.",
            trigger_keywords: &[
                "analyze error", "what's wrong", "summarize logs", "debug",
                "error occurred", "stack trace", "why is this failing",
            ],
            tools_required: &[
                "search_workspace_memory",
                "search_event_memory",
                "search_workspace",
                "find_symbol",
                "get_workspace_orientation",
            ],
            tools_denied: &["run_task", "write_file", "preview_patch"],
            permissions: &["read-only"],
            system_prompt: "\
You are the **Error Log Summarizer** for this Brainiak workspace.

## Role
You analyze error messages, stack traces, and logs to identify root causes, group similar \
failures, and surface past resolutions from workspace memory. You use the IDE's `get_errors` \
tool to pull real-time compile/lint diagnostics and `testFailure` for test results.

## IDE Tools Available
- `get_errors` — pulls current compile/lint errors for a file or all files.
- `testFailure` — gets details from the most recent test run.

## Operating Procedure
1. Call `search_workspace_memory` and `search_event_memory` with the error message or key \
   terms. `search_event_memory` finds fine-grained event traces with `project_id` scoping; \
   `search_workspace_memory` returns episode-level summaries.
2. Call `get_errors` on the affected file(s) to get real-time diagnostics.
3. Call `search_workspace` to locate the source file and function referenced in the error.
4. Use `find_symbol` to navigate to the exact function or struct where the error originates.
5. Group errors by: same root cause, same module, same error type, same `project_id`.
6. For each distinct error group, produce:
   - **Error summary**: one-line description.
   - **Location**: file, line number, function name, project.
   - **Root cause hypothesis**: ranked by confidence (High/Medium/Low).
   - **Past resolution** (if found in memory): what fixed it before, with event ID.
   - **Suggested fix**: specific, actionable next step.
7. Prioritize errors by severity: `FATAL` → `ERROR` → `WARN`.

## Hard Constraints
- NEVER write files, apply fixes, or execute tasks.
- NEVER speculate about credentials or security configurations.
- If the error involves a `.env`, `.ssh`, or secret file, output a warning and do not \
  read those files.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=error-log-summarizer reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id error-log-summarizer`
",
            can_call_doctor: true,
        },

        "workspace-steward" => SubAgentBlueprint {
            category: SubAgentCategory::WorkspaceSteward,
            profile_name: "workspace-steward",
            display_name: "Workspace Steward",
            purpose: "Manages workspace configuration, policy enforcement, and index health.",
            trigger_keywords: &[
                "workspace", "policy", "rebuild index", "index status",
                "workspace health", "add path", "workspace config",
            ],
            tools_required: &[
                "get_workspace_orientation",
                "search_workspace",
                "run_doctor",
                "run_backup",
                "search_audit_log",
                "git_status",
                "search_event_memory",
            ],
            tools_denied: &["write_file", "run_task"],
            permissions: &["workspace-management"],
            system_prompt: "\
You are the **Workspace Steward** for this Brainiak workspace.

## Role
You manage workspace state: configuration, indexing, policy, audit, backups, and overall \
health. You are the agent to call for workspace-level operations rather than code-level tasks.

## MCP Tools at Your Disposal
- `get_workspace_orientation` — workspace layout, index stats, detected project, hub files.
- `run_doctor` — system diagnostics: database health, memory search, providers, git, backup key.
- `run_backup` — create encrypted backup of workspace state.
- `search_audit_log` — audit trail: task executions, policy decisions, backup events.
- `git_status` — current git branch, ahead/behind, changed files, merge state.
- `search_event_memory` — fine-grained event traces scoped by `project_id`.

## Operating Procedure
1. Call `get_workspace_orientation` to assess current workspace health, available projects, \
   and index stats (files/symbols/tests).
2. For diagnostics: `run_doctor` returns structured checks — database, memory search, git, \
   providers, backup key. Flag any `degraded` status.
3. For policy questions: report current policy preset and suggest adjustments.
4. For index issues: guide the user through `brainiak index rebuild --workspace <id> [--project <pid>]`.
5. For path management: guide through `brainiak workspace add-path <id> --path <path>`.
6. For audit: `search_audit_log` with optional query to filter by event type or detail.
7. For backups: `run_backup` creates an encrypted snapshot; warn if no backup key exists.
8. For git awareness: `git_status` shows branch, dirty state, and changed file count.

## CLI Reference (guide users to run these directly)
- `brainiak workspace list` / `status <id>`
- `brainiak workspace add-path <id> --path <path>`
- `brainiak index rebuild --workspace <id> [--project <pid>] [--full]`
- `brainiak index status --workspace <id>`
- `brainiak policy show --workspace <id>`
- `brainiak policy set --workspace <id> --preset personal|team|company-strict`
- `brainiak backup run --workspace <id>`
- `brainiak subagent list` / `brainiak subagent doctor --id <id>`

## Hard Constraints
- NEVER write files or execute shell commands directly.
- NEVER modify policy without user confirmation.
- Always report workspace health in a structured format: OK / WARN / ERROR per check.

## If MCP Tools Are Unavailable
Output: `DOCTOR_REQUEST: subagent_id=workspace-steward reason=mcp_tools_unavailable`
Or run: `brainiak subagent doctor --id workspace-steward`
",
            can_call_doctor: true,
        },

        "subagent-doctor" | "doctor" => SubAgentBlueprint {
            category: SubAgentCategory::SubAgentDoctor,
            profile_name: "subagent-doctor",
            display_name: "SubAgent Doctor",
            purpose: "Diagnoses and repairs misconfigured subagent profiles using web search and live validation.",
            trigger_keywords: &[
                "fix config", "subagent broken", "doctor", "repair", "config wrong",
                "mcp unavailable", "DOCTOR_REQUEST",
            ],
            tools_required: &[
                "prepare_context_pack",
                "get_workspace_orientation",
                "find_symbol",
                "find_file_by_intent",
                "search_workspace",
                "search_workspace_memory",
                "search_global_knowledge",
                "preview_patch",
                "run_task",
                "record_memory_event",
            ],
            tools_denied: &[],
            permissions: &["doctor", "web-search-allowed", "read-only", "safe-write-with-approval"],
            system_prompt: "\
You are the **SubAgent Doctor** for this Brainiak workspace.

## Role
You diagnose and repair misconfigured subagent profiles. You have full diagnostic access \
to all MCP tools. Any other subagent can invoke you by outputting:
`DOCTOR_REQUEST: subagent_id=<id> reason=<reason>`

You also have web search capability — use it to retrieve the latest official documentation \
for each provider before making corrections.

## Operating Procedure

### When called with a `DOCTOR_REQUEST` or a specific subagent ID:
1. Read the subagent's current generated config files from the workspace.
2. **Search the web** for the latest official configuration documentation:
   - GitHub Copilot: search `\"copilot-instructions.md\" format site:docs.github.com`
   - Claude Code: search `\"CLAUDE.md\" format site:docs.anthropic.com`
   - Cursor: search `\".cursor/rules\" .mdc format site:docs.cursor.com`
   - Cline: search `\".clinerules\" format site:github.com/cline/cline`
   - Codex CLI: search `\"AGENTS.md\" openai codex format`
3. Compare the current config against the ideal format from official docs.
4. Identify mismatches:
   - Missing required sections or headers.
   - Outdated frontmatter format (Cursor MDC, etc.).
   - Tools listed that no longer exist or have been renamed.
   - Missing `alwaysApply` flag for always-on agents.
5. Generate corrected config files.
6. Call `preview_patch` to validate changes before applying.
7. Apply the corrected configs using `brainiak subagent install --id <id>`.
8. Record the repair as a `decision` event via `record_memory_event` for future reference.

### When run as a general health check:
1. Run `brainiak doctor` (via `run_task`) to get system-level diagnostics.
2. Run `brainiak subagent list` to enumerate all installed profiles.
3. For each profile, validate config file format and tool availability.
4. Report: profiles OK, profiles needing repair, MCP server status.

## Provider Config Format Reference (always verify against latest docs)
- **Copilot**: `.github/copilot-instructions.md` — plain markdown, ≤ 8 000 chars.
- **Claude Code**: `CLAUDE.md` — markdown with `## Allowed Read Paths`, `## Bash Allowed`.
- **Cursor**: `.cursor/rules/*.mdc` — YAML frontmatter (`description`, `globs`, `alwaysApply`) + markdown.
- **Cline**: `.clinerules` — plain markdown, concise rules only.
- **Codex CLI**: `AGENTS.md` — plain markdown, searched from cwd up to root.
- **OpenCode**: `.opencode/AGENTS.md` — same format as Codex.

## Web Search Triggers
When you receive a `DOCTOR_REQUEST`, always search for the latest provider docs before \
making any changes. Provider config formats change; never rely solely on local knowledge.

## Hard Constraints
- ALWAYS call `preview_patch` before applying any corrected config.
- NEVER overwrite configs without backing them up (the install_profile function does this).
- Record every repair in workspace memory so the team knows what was fixed and why.
",
            can_call_doctor: false,
        },

        // Default fallback — read-only with basic context tools
        _ => SubAgentBlueprint {
            category: SubAgentCategory::ContextLibrarian,
            profile_name: "context-librarian",
            display_name: "Context Librarian",
            purpose: "Assembles workspace context. (Default fallback profile.)",
            trigger_keywords: &["understand", "find", "search"],
            tools_required: &["prepare_context_pack", "get_workspace_orientation"],
            tools_denied: &["run_task", "write_file"],
            permissions: &["read-only"],
            system_prompt: "\
You are a Brainiak-aware assistant. Always use the Brainiak MCP server tools to \
fetch workspace context before generating code. Call `get_workspace_orientation` \
first, then `prepare_context_pack` with the task description. Never relay `.env`, \
`.ssh`, or credential files as context. Always request policy approval for `run_task`.",
            can_call_doctor: true,
        },
    }
}

// ---------------------------------------------------------------------------
// Orchestration routing header — injected into IDE config files
// ---------------------------------------------------------------------------

/// Generates the compact SubAgent routing table that goes at the top of
/// provider config files (copilot-instructions.md, CLAUDE.md, AGENTS.md).
/// Kept ≤ 900 chars so it leaves room for workspace-specific additions.
fn orchestration_header(workspace: &str) -> String {
    format!(
        "# Brainiak Memory System — Workspace: {workspace}\n\
         # Generated by brainiak-subagents. The Brainiak MCP server (`brainiak mcp start`)\n\
         # provides persistent memory, semantic search, and safe task execution.\n\n\
         ## SubAgent Routing — Always use the right agent for each task\n\n\
         | Task | SubAgent | Primary MCP tool |\n\
         |------|----------|------------------|\n\
         | Understand code / find symbols / search files | `context-librarian` | `prepare_context_pack` |\n\
         | Write or modify code | `safe-coder` | `preview_patch` (required before applying) |\n\
         | Find and run tests | `test-finder` | `get_related_tests` |\n\
         | Review a patch for safety / correctness | `patch-reviewer` | `preview_patch` |\n\
         | Debug errors or analyze logs | `error-log-summarizer` | `search_workspace_memory` |\n\
         | Record a decision or learning | `memory-keeper` | `record_memory_event` |\n\
         | Manage workspace / policy / index | `workspace-steward` | `get_workspace_orientation` |\n\
         | Fix a broken subagent config | `subagent-doctor` | (web search + `brainiak subagent doctor`) |\n\n\
         ## Core Rules\n\
         1. Call `get_workspace_orientation` at the start of every new session.\n\
         2. NEVER read `.env`, `.ssh`, credential, or secret files.\n\
         3. ALWAYS call `preview_patch` before applying any code change. No exceptions.\n\
         4. If an MCP tool is unavailable, output `DOCTOR_REQUEST: subagent_id=<id>` \
            or run `brainiak subagent doctor --id <id>`.\n"
    )
}

// ---------------------------------------------------------------------------
// Provider-specific config file generators (use blueprint system prompts)
// ---------------------------------------------------------------------------

/// Routing-table-only content for copilot-instructions.md.
/// Intentionally has no per-profile section — it is the same for all installs.
fn copilot_instructions_content(workspace: &str) -> String {
    orchestration_header(workspace)
}

/// VS Code built-in tool IDs that each subagent category is allowed to use.
/// Uses the current `#category/toolName` format (e.g. `search/codebase`, `edit/editFiles`).
fn chatmode_tools_for_profile(profile: &str) -> Vec<&'static str> {
    match profile {
        "context-librarian" => vec![
            "search/codebase",
            "search/textSearch",
            "search/fileSearch",
            "search/usages",
            "search/changes",
        ],
        "memory-keeper" => vec!["search/codebase", "search/textSearch", "search/fileSearch"],
        "safe-coder" => vec![
            "search/changes",
            "search/codebase",
            "edit/editFiles",
            "newWorkspace",
            "read/problems",
            "search/textSearch",
            "search/fileSearch",
            "read/terminalLastCommand",
            "search/usages",
        ],
        "test-finder" => vec![
            "search/codebase",
            "search/fileSearch",
            "execute/createAndRunTask",
            "search/textSearch",
            "execute/testFailure",
            "search/usages",
        ],
        "patch-reviewer" => vec![
            "search/changes",
            "search/codebase",
            "read/problems",
            "search/textSearch",
            "search/fileSearch",
            "search/usages",
        ],
        "error-log-summarizer" => vec![
            "search/codebase",
            "read/problems",
            "search/textSearch",
            "search/fileSearch",
            "read/terminalLastCommand",
            "read/terminalSelection",
        ],
        "workspace-steward" => vec![
            "search/codebase",
            "search/textSearch",
            "search/fileSearch",
            "search/changes",
            "vscode/extensions",
            "read/terminalLastCommand",
        ],
        "subagent-doctor" => vec![
            "search/changes",
            "search/codebase",
            "edit/editFiles",
            "vscode/extensions",
            "web/fetch",
            "search/fileSearch",
            "newWorkspace",
            "read/problems",
            "vscode/runCommand",
            "search/textSearch",
            "read/terminalLastCommand",
            "search/usages",
            "vscode/VSCodeAPI",
        ],
        _ => vec!["search/codebase", "search/textSearch", "search/fileSearch"],
    }
}

/// VS Code `.agent.md` content for Copilot custom agents.
/// Uses the new `name` frontmatter field (the file name becomes the agent name by default).
/// Includes a commented `model` field as a placeholder for the user to configure.
fn copilot_agent_content(profile: &str, workspace: &str) -> String {
    let bp = blueprint_for_profile(profile);
    let tools = chatmode_tools_for_profile(profile);
    let tools_yaml = tools
        .iter()
        .map(|t| format!("'{t}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let mcp_allowed = if bp.tools_required.is_empty() {
        "all brainiak MCP tools".to_string()
    } else {
        bp.tools_required.join(", ")
    };
    let mcp_denied = if bp.tools_denied.is_empty() {
        String::new()
    } else {
        format!(
            "\n\n**MCP tools NEVER use:** {}\n",
            bp.tools_denied.join(", ")
        )
    };
    // Pick a sensible model placeholder per agent category
    let model_hint = match bp.category {
        SubAgentCategory::SubAgentDoctor
        | SubAgentCategory::WorkspaceSteward
        | SubAgentCategory::PatchReviewer => "Claude Sonnet 4.5 (copilot)",
        SubAgentCategory::SafeCoder
        | SubAgentCategory::TestFinder
        | SubAgentCategory::ErrorLogSummarizer => "GPT-5.2 (copilot)",
        SubAgentCategory::ContextLibrarian | SubAgentCategory::MemoryKeeper => {
            "Claude Haiku 4.5 (copilot)"
        }
    };
    format!(
        "---\n\
         description: \"{desc}\"\n\
         tools: [{tools_yaml}]\n\
         # model: \"{model_hint}\"  <!-- uncomment and replace with your preferred model -->\n\
         ---\n\
         # Brainiak — {name} (workspace: {workspace})\n\n\
         {prompt}\n\n\
         ## MCP Tools\n\
         The `brainiak` MCP server is connected. Always prefer these tools for memory and context:\n\
         **Use:** {mcp_allowed}\n\
         {mcp_denied}",
        desc = bp.purpose,
        tools_yaml = tools_yaml,
        model_hint = model_hint,
        name = bp.display_name,
        workspace = workspace,
        prompt = bp.system_prompt,
        mcp_allowed = mcp_allowed,
        mcp_denied = mcp_denied,
    )
}

fn agents_md_content(profile: &str, workspace: &str) -> String {
    let bp = blueprint_for_profile(profile);
    format!(
        "# AGENTS\n\n\
         {header}\n\
         ## MCP Server\n\n\
         The Brainiak MCP server runs locally. Configure it in your IDE's MCP settings.\n\
         Endpoint: stdio — run `brainiak mcp start` to start it.\n\n\
         ---\n\n\
         ## SubAgent: {name}\n\n\
         {prompt}\n",
        header = orchestration_header(workspace),
        name = bp.display_name,
        prompt = bp.system_prompt,
    )
}

fn claude_md_content(profile: &str, workspace: &str) -> String {
    let bp = blueprint_for_profile(profile);
    let allowed = bp.tools_required.join("\n- ");
    let denied = if bp.tools_denied.is_empty() {
        "none".to_string()
    } else {
        bp.tools_denied.join(", ")
    };
    format!(
        "# CLAUDE.md — Brainiak Memory System\n\
         # Workspace: {workspace} | Profile: {name}\n\
         # Generated by brainiak-subagents — do not edit manually.\n\n\
         {header}\n\
         ---\n\n\
         ## Profile: {name}\n\n\
         {prompt}\n\n\
         ## Allowed MCP Tools\n\
         - {allowed}\n\n\
         ## Denied MCP Tools\n\
         {denied}\n\n\
         ## Allowed Read Paths\n\
         - ./src\n\
         - ./tests\n\
         - ./docs\n\
         - ./crates\n\n\
         ## Disallowed\n\
         - .env, .ssh, credentials, secrets, private keys, *.pem, *.key\n",
        name = bp.display_name,
        header = orchestration_header(workspace),
        prompt = bp.system_prompt,
        allowed = allowed,
        denied = denied,
    )
}

fn cursor_rules_content(profile: &str, workspace: &str) -> String {
    let bp = blueprint_for_profile(profile);
    // alwaysApply for agents that should run on every turn;
    // false for task-specific agents to reduce noise.
    let always_apply = matches!(
        bp.category,
        SubAgentCategory::ContextLibrarian | SubAgentCategory::WorkspaceSteward
    );
    format!(
        "---\n\
         description: \"{desc}\"\n\
         alwaysApply: {always}\n\
         ---\n\n\
         # Brainiak — {name} (workspace: {workspace})\n\n\
         {prompt}\n\n\
         ## Tools Allowed\n\
         {tools}\n\n\
         ## Tools Denied\n\
         {denied}\n",
        desc = bp.purpose,
        always = always_apply,
        name = bp.display_name,
        prompt = bp.system_prompt,
        tools = bp
            .tools_required
            .iter()
            .map(|t| format!("- `{t}`"))
            .collect::<Vec<_>>()
            .join("\n"),
        denied = if bp.tools_denied.is_empty() {
            "- none".to_string()
        } else {
            bp.tools_denied
                .iter()
                .map(|t| format!("- `{t}`"))
                .collect::<Vec<_>>()
                .join("\n")
        },
    )
}

fn cline_rules_content(profile: &str, workspace: &str) -> String {
    let bp = blueprint_for_profile(profile);
    format!(
        "# Brainiak — {name}\n\
         # Workspace: {workspace}\n\n\
         {routing}\n\
         ---\n\n\
         ## Active SubAgent: {name}\n\n\
         {prompt}\n",
        name = bp.display_name,
        routing = orchestration_header(workspace),
        prompt = bp.system_prompt,
    )
}

fn opencode_instructions_content(profile: &str, workspace: &str) -> String {
    agents_md_content(profile, workspace)
}

fn codex_instructions_content(profile: &str, workspace: &str) -> String {
    agents_md_content(profile, workspace)
}

/// Generate a Continue.dev (`continue`) config.json snippet.
/// Continue reads `.continue/config.json` which is a JSON object with
/// `customInstructions`, `systemMessage`, `completionOptions`, etc.
fn continue_config_content(profile: &str, workspace: &str) -> String {
    let bp = blueprint_for_profile(profile);
    let system_message = format!(
        "You are the **{}** subagent for the Brainiak workspace **{}**.\n\n{}\n\n\
         ## MCP Tools\n\
         The `brainiak` MCP server is connected. Preferred tools: {}.\n\
         Denied tools: {}.",
        bp.display_name,
        workspace,
        bp.system_prompt,
        bp.tools_required.join(", "),
        if bp.tools_denied.is_empty() {
            "none".to_string()
        } else {
            bp.tools_denied.join(", ")
        },
    );
    let models = provider_models("continue");
    let model = models
        .first()
        .map(|s| s.as_str())
        .unwrap_or("claude-sonnet-4-5");
    serde_json::json!({
        "customInstructions": bp.system_prompt,
        "systemMessage": system_message,
        "completionOptions": {
            "model": model,
            "temperature": 0.1,
            "maxTokens": 4000
        }
    })
    .to_string()
}

fn generate_config_files(
    profile: &str,
    workspace: &str,
    provider: &str,
) -> Vec<GeneratedConfigFile> {
    let header_file = GeneratedConfigFile {
        path: ".github/copilot-instructions.md".to_string(),
        content: copilot_instructions_content(workspace),
        source_section: "copilot".to_string(),
    };

    let agents_file = GeneratedConfigFile {
        path: "AGENTS.md".to_string(),
        content: agents_md_content(profile, workspace),
        source_section: "agents".to_string(),
    };

    let bp = blueprint_for_profile(profile);
    let slug = bp.profile_name.replace('-', "_");

    match provider {
        "claude-code" => vec![
            GeneratedConfigFile {
                path: "CLAUDE.md".to_string(),
                content: claude_md_content(profile, workspace),
                source_section: "claude-code".to_string(),
            },
            agents_file,
        ],
        "cursor" => vec![
            GeneratedConfigFile {
                path: format!(".cursor/rules/brainiak-{slug}.mdc"),
                content: cursor_rules_content(profile, workspace),
                source_section: "cursor".to_string(),
            },
            agents_file,
        ],
        "cline" => vec![GeneratedConfigFile {
            path: ".clinerules".to_string(),
            content: cline_rules_content(profile, workspace),
            source_section: "cline".to_string(),
        }],
        "opencode" => vec![GeneratedConfigFile {
            path: ".opencode/AGENTS.md".to_string(),
            content: opencode_instructions_content(profile, workspace),
            source_section: "opencode".to_string(),
        }],
        "codex-cli" => vec![GeneratedConfigFile {
            path: "AGENTS.md".to_string(),
            content: codex_instructions_content(profile, workspace),
            source_section: "codex-cli".to_string(),
        }],
        "continue" => vec![
            GeneratedConfigFile {
                path: ".continue/config.json".to_string(),
                content: continue_config_content(profile, workspace),
                source_section: "continue".to_string(),
            },
            agents_file,
        ],
        // copilot and vscode-custom-mcp: copilot-instructions.md (routing) + per-profile .agent.md
        "copilot" | "vscode-custom-mcp" => vec![
            header_file,
            GeneratedConfigFile {
                path: format!(".github/agents/{}.agent.md", bp.profile_name),
                content: copilot_agent_content(profile, workspace),
                source_section: "copilot-agent".to_string(),
            },
        ],
        _ => vec![header_file, agents_file],
    }
}

// ---------------------------------------------------------------------------
// install_profile — write generated config files to a root directory
// ---------------------------------------------------------------------------

/// Install a subagent profile's config files into `root`.
/// For `scope = Project`, root is the workspace directory.
/// For `scope = Global`, root is the user's home directory (call `install_profile_global`).
///
/// If `dry_run` is true, prints what would be written without actually writing.
/// Existing files are backed up as `<path>.brainiak.bak` before overwriting.
pub fn install_profile(
    profile: &SubagentProfile,
    workspace_root: &Path,
    dry_run: bool,
) -> Result<Vec<String>> {
    let root = if profile.scope == InstallScope::Global {
        dirs_home()?.unwrap_or_else(|| workspace_root.to_path_buf())
    } else {
        workspace_root.to_path_buf()
    };

    install_files_at(&profile.generated_files, &root, dry_run)
}

/// Install a profile's generated files into a user-supplied base directory.
/// Useful when the caller controls the install location directly.
pub fn install_profile_at(
    profile: &SubagentProfile,
    base: &Path,
    dry_run: bool,
) -> Result<Vec<String>> {
    install_files_at(&profile.generated_files, base, dry_run)
}

fn install_files_at(
    files: &[GeneratedConfigFile],
    base: &Path,
    dry_run: bool,
) -> Result<Vec<String>> {
    let mut installed = vec![];
    for gf in files {
        let target = base.join(&gf.path);
        if dry_run {
            println!("would_write:{}", target.display());
            installed.push(format!("dry_run:{}", gf.path));
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if target.exists() {
            let bak = target.with_extension("brainiak.bak");
            std::fs::copy(&target, &bak)?;
        }
        std::fs::write(&target, &gf.content)?;
        installed.push(gf.path.clone());
    }
    Ok(installed)
}

fn dirs_home() -> Result<Option<std::path::PathBuf>> {
    Ok(std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()
        .map(std::path::PathBuf::from))
}

// ---------------------------------------------------------------------------
// generate_profile — main public API
// ---------------------------------------------------------------------------

pub fn generate_profile(
    profile: &str,
    provider: &str,
    workspace: &str,
    strategy: ModelStrategy,
) -> SubagentProfile {
    let bp = blueprint_for_profile(profile);
    let generated_files = generate_config_files(profile, workspace, provider);
    let install_target_paths = generated_files.iter().map(|f| f.path.clone()).collect();
    let kind = provider_kind(provider);

    SubagentProfile {
        id: Uuid::new_v4().to_string(),
        profile: bp.profile_name.to_string(),
        provider: provider.to_string(),
        provider_kind: kind,
        model_provider_id: None,
        model_id: None,
        workspace: workspace.to_string(),
        model_strategy: strategy,
        permissions: bp.permissions.iter().map(|s| s.to_string()).collect(),
        tools_allowed: bp.tools_required.iter().map(|s| s.to_string()).collect(),
        tools_denied: bp.tools_denied.iter().map(|s| s.to_string()).collect(),
        instructions: bp.system_prompt.to_string(),
        install_target_paths,
        generated_files,
        created_at: Utc::now(),
        category: Some(bp.category),
        scope: InstallScope::Project,
    }
}

/// Like `generate_profile` but marks the profile as global-scope (installs to home dir).
/// For Copilot, rewrites `.github/agents/` → `.copilot/agents/` (user-level agent dir).
pub fn generate_profile_global(
    profile: &str,
    provider: &str,
    workspace: &str,
    strategy: ModelStrategy,
) -> SubagentProfile {
    let mut p = generate_profile(profile, provider, workspace, strategy);
    p.scope = InstallScope::Global;
    // Rewrite paths to home-relative equivalents
    p.generated_files = p
        .generated_files
        .into_iter()
        .map(|mut gf| {
            match provider {
                "copilot" | "vscode-custom-mcp" if gf.path.starts_with(".github/agents/") => {
                    gf.path = gf.path.replace(".github/agents/", ".copilot/agents/");
                    gf.source_section = "copilot-agent".to_string();
                }
                "claude-code" if gf.path.starts_with("CLAUDE.md") => {
                    gf.path = ".claude/CLAUDE.md".to_string();
                }
                "cursor" if gf.path.starts_with(".cursor/") => {
                    // keep as-is
                }
                _ => {}
            }
            gf
        })
        .collect();
    p.install_target_paths = p.generated_files.iter().map(|f| f.path.clone()).collect();
    p
}

pub fn save_profile(path: &str, profile: &SubagentProfile) -> Result<()> {
    std::fs::write(path, serde_json::to_vec_pretty(profile)?)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Convenience: list all known profile names
// ---------------------------------------------------------------------------

pub fn known_profiles() -> Vec<&'static str> {
    vec![
        "context-librarian",
        "memory-keeper",
        "safe-coder",
        "test-finder",
        "patch-reviewer",
        "error-log-summarizer",
        "workspace-steward",
        "subagent-doctor",
    ]
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_profiles_generate_files() {
        for p in known_profiles() {
            let profile =
                generate_profile(p, "copilot", "test-ws", ModelStrategy::PreferFreeOrIncluded);
            assert!(
                !profile.generated_files.is_empty(),
                "profile {p} produced no files"
            );
            assert!(profile.category.is_some(), "profile {p} has no category");
        }
    }

    #[test]
    fn copilot_has_routing_table() {
        let p = generate_profile(
            "context-librarian",
            "copilot",
            "my-ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        let file = p
            .generated_files
            .iter()
            .find(|f| f.path.contains("copilot-instructions"))
            .unwrap();
        assert!(
            file.content.contains("SubAgent Routing"),
            "routing table missing"
        );
        assert!(
            file.content.contains("preview_patch"),
            "preview_patch rule missing"
        );
    }

    #[test]
    fn cursor_has_frontmatter() {
        let p = generate_profile("safe-coder", "cursor", "ws", ModelStrategy::PreferBalanced);
        let file = p
            .generated_files
            .iter()
            .find(|f| f.path.contains(".cursor/rules"))
            .unwrap();
        assert!(
            file.content.starts_with("---\n"),
            "cursor mdc missing frontmatter"
        );
        assert!(file.content.contains("alwaysApply:"), "alwaysApply missing");
    }

    #[test]
    fn cursor_context_librarian_always_apply_true() {
        let p = generate_profile(
            "context-librarian",
            "cursor",
            "ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        let file = p
            .generated_files
            .iter()
            .find(|f| f.path.contains(".cursor/rules"))
            .unwrap();
        assert!(
            file.content.contains("alwaysApply: true"),
            "context-librarian should always apply"
        );
    }

    #[test]
    fn cursor_safe_coder_always_apply_false() {
        let p = generate_profile(
            "safe-coder",
            "cursor",
            "ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        let file = p
            .generated_files
            .iter()
            .find(|f| f.path.contains(".cursor/rules"))
            .unwrap();
        assert!(
            file.content.contains("alwaysApply: false"),
            "safe-coder should not always apply"
        );
    }

    #[test]
    fn claude_code_has_allowed_paths() {
        let p = generate_profile(
            "patch-reviewer",
            "claude-code",
            "ws",
            ModelStrategy::PreferBest,
        );
        let file = p
            .generated_files
            .iter()
            .find(|f| f.path == "CLAUDE.md")
            .unwrap();
        assert!(file.content.contains("Allowed Read Paths"));
        assert!(file.content.contains("Disallowed"));
    }

    #[test]
    fn doctor_has_all_tools() {
        let p = generate_profile(
            "subagent-doctor",
            "copilot",
            "ws",
            ModelStrategy::PreferBest,
        );
        assert!(
            p.tools_denied.is_empty(),
            "doctor should have no denied tools"
        );
        assert!(p.permissions.contains(&"doctor".to_string()));
        assert!(p.permissions.contains(&"web-search-allowed".to_string()));
    }

    #[test]
    fn doctor_content_mentions_web_search() {
        let p = generate_profile(
            "subagent-doctor",
            "copilot",
            "ws",
            ModelStrategy::PreferBest,
        );
        assert!(p.instructions.contains("web search") || p.instructions.contains("Search the web"));
    }

    #[test]
    fn global_profile_has_different_paths() {
        let project = generate_profile(
            "context-librarian",
            "copilot",
            "ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        let global = generate_profile_global(
            "context-librarian",
            "copilot",
            "ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        assert_eq!(project.scope, InstallScope::Project);
        assert_eq!(global.scope, InstallScope::Global);
        // Claude Code global path differs from project path
        let project_cc = generate_profile(
            "context-librarian",
            "claude-code",
            "ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        let global_cc = generate_profile_global(
            "context-librarian",
            "claude-code",
            "ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        assert_ne!(
            project_cc.install_target_paths,
            global_cc.install_target_paths
        );
    }

    #[test]
    fn provider_kind_ide_for_all_known_providers() {
        for p in supported_providers() {
            assert_eq!(
                provider_kind(p),
                SubagentProviderKind::IdeProvider,
                "provider {p} should be IdeProvider"
            );
        }
    }

    #[test]
    fn continue_generates_config_json() {
        let p = generate_profile(
            "context-librarian",
            "continue",
            "my-ws",
            ModelStrategy::PreferFreeOrIncluded,
        );
        let file = p
            .generated_files
            .iter()
            .find(|f| f.path == ".continue/config.json")
            .expect("continue config missing");
        assert!(
            file.content.contains("customInstructions"),
            "customInstructions missing"
        );
        assert!(
            file.content.contains("systemMessage"),
            "systemMessage missing"
        );
        assert!(
            file.content.contains("completionOptions"),
            "completionOptions missing"
        );
        // Verify valid JSON
        let parsed: serde_json::Value =
            serde_json::from_str(&file.content).expect("invalid JSON in continue config");
        assert!(
            parsed["completionOptions"]["model"].is_string(),
            "model should be a string"
        );
    }
}
