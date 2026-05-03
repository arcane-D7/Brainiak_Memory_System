use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelStrategy {
    PreferFreeOrIncluded,
    PreferLowCost,
    PreferBalanced,
    PreferBest,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentProfile {
    pub id: String,
    pub profile: String,
    pub provider: String,
    pub workspace: String,
    pub model_strategy: ModelStrategy,
    pub permissions: Vec<String>,
    pub tools_allowed: Vec<String>,
    pub tools_denied: Vec<String>,
    pub instructions: String,
}

pub fn supported_providers() -> Vec<&'static str> {
    vec![
        "copilot",
        "claude-code",
        "cursor",
        "cline",
        "opencode",
        "codex-cli",
        "vscode-custom-mcp",
    ]
}

pub fn provider_models(provider: &str) -> Vec<String> {
    match provider {
        "copilot" => vec!["copilot-included".to_string(), "gpt-4.1".to_string()],
        "claude-code" => vec!["haiku".to_string(), "sonnet".to_string()],
        "cursor" => vec!["cursor-small".to_string(), "cursor-pro".to_string()],
        _ => vec!["default-small".to_string()],
    }
}

pub fn generate_profile(profile: &str, provider: &str, workspace: &str, strategy: ModelStrategy) -> SubagentProfile {
    let (permissions, tools_allowed, tools_denied) = match profile {
        "context-librarian" => (
            vec!["read-only".to_string()],
            vec!["prepare_context_pack".to_string(), "find_symbol".to_string()],
            vec!["run_task".to_string(), "write_file".to_string()],
        ),
        "safe-coder" => (
            vec!["project-read".to_string(), "safe-write-with-approval".to_string()],
            vec!["prepare_context_pack".to_string(), "validate_patch".to_string(), "run_task".to_string()],
            vec!["raw_shell".to_string()],
        ),
        _ => (
            vec!["read-only".to_string()],
            vec!["prepare_context_pack".to_string()],
            vec!["run_task".to_string()],
        ),
    };

    SubagentProfile {
        id: format!("brainiak-{}-{}", profile, workspace),
        profile: profile.to_string(),
        provider: provider.to_string(),
        workspace: workspace.to_string(),
        model_strategy: strategy,
        permissions,
        tools_allowed,
        tools_denied,
        instructions: "Always request minimal context via Brainiak MCP and never bypass policy.".to_string(),
    }
}

pub fn save_profile(path: &str, profile: &SubagentProfile) -> Result<()> {
    std::fs::write(path, serde_json::to_vec_pretty(profile)?)?;
    Ok(())
}
