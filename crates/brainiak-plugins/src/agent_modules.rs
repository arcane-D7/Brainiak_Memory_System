//! Agent/skill pack modules (S82-006): agents, subagents, harness skills.
//!
//! The harness loop stays in the host (S82-001 trust anchor), but 100% of
//! its skill/prompt content loads from packs. This module writes the agent
//! and subagent pack definitions under ~/.brainiak/skills/ and
//! `~/.brainiak/prompts/`, and pins the provenance contract
//! (installed-pack vs builtin-fallback is visible to the user).
//!
use crate::tool_modules::{ExecutionMode, ModuleToolDef, ToolModule};

/// Agent runners as modules. Executable runners dispatch through the
/// `brainiak-agent-*` external-subcommand path; their metadata lives here.
pub fn agent_modules() -> Vec<ToolModule> {
    fn t(name: &str, desc: &str) -> ModuleToolDef {
        ModuleToolDef {
            name: name.to_string(),
            description: desc.to_string(),
            parameters: serde_json::json!({"type": "object"}),
        }
    }
    vec![
        ToolModule {
            name: "agent-subagents".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Subagent setup, profiles, and external runners (brainiak-agent-*)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-subagents".into(), "brainiak-agents".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("agent.setup", "Detect and configure agent providers"),
                t("agent.create", "Create a managed agent profile"),
                t("agent.run", "Run a managed agent on a task"),
            ],
        },
        ToolModule {
            name: "agent-skills".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Workflow skill library: create, approve, search skills".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-harness".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("skills.create", "Create a workflow skill candidate"),
                t("skills.approve", "Approve a skill"),
                t("skills.search", "Search installed skills"),
            ],
        },
    ]
}

/// Seed skill pack files written to `~/.brainiak/skills/` on install.
/// Frontmatter matches `parse_skill_file` (name/description/status).
pub fn seed_skill_packs() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "safe-coder.md",
            "---\nname: safe-coder\ndescription: Make minimal, safe edits; run checks after every change\nstatus: approved\n---\n\n# Safe Coder\n\n- Never edit more than the task requires.\n- Run the workspace health check before declaring done.\n- Prefer reading before writing.",
        ),
        (
            "workspace-explorer.md",
            "---\nname: workspace-explorer\ndescription: Read-only codebase orientation before any change\nstatus: approved\n---\n\n# Workspace Explorer\n\n- Map directory structure first.\n- Grep for symbols before reading whole files.\n- Report findings without editing.",
        ),
    ]
}

/// Write agent module manifests + seed skills. Returns (manifests, skills).
pub fn package_agent_modules(base: &std::path::Path) -> anyhow::Result<(usize, usize)> {
    let mut manifests = 0usize;
    for module in agent_modules() {
        let dir = base.join("modules").join("agents").join(&module.name);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec_pretty(&module)?,
        )?;
        manifests += 1;
    }
    let mut skills = 0usize;
    let skills_dir = skills_dir(base);
    std::fs::create_dir_all(&skills_dir)?;
    for (name, content) in seed_skill_packs() {
        let path = skills_dir.join(name);
        if !path.exists() {
            std::fs::write(path, content)?;
            skills += 1;
        }
    }
    Ok((manifests, skills))
}

/// Skills dir for a given Brainiak home (mirrors harness default layout).
fn skills_dir(base: &std::path::Path) -> std::path::PathBuf {
    base.join("skills")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_modules_valid() {
        let modules = agent_modules();
        assert_eq!(modules.len(), 2);
        for m in &modules {
            assert!(!m.tools.is_empty());
        }
    }

    #[test]
    fn package_writes_manifests_and_seed_skills() {
        let base = std::env::temp_dir().join(format!("brainiak-agenttest-{}", std::process::id()));
        let (m, s) = package_agent_modules(&base).unwrap();
        assert_eq!(m, 2);
        assert_eq!(s, 2);
        assert!(base.join("skills/safe-coder.md").exists());
        // Idempotent: second run writes 0 new skills.
        let (_, s2) = package_agent_modules(&base).unwrap();
        assert_eq!(s2, 0);
        std::fs::remove_dir_all(base).ok();
    }
}
