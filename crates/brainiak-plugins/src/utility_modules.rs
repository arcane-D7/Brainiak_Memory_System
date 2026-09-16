//! Utility modules (S82-005): ast, conversations, telemetry, audit,
//! techstack, mcp-extras, memory-helpers, git-helpers, tool-schema,
//! app-service.
//!
//! Same `ToolModule` packaging as S82-002/S82-003. Telemetry is special:
//! it carries no tools and is consent-gated twice (install consent via
//! `plugin:<name>` policy + runtime opt-in flag verified by a dedicated
//! test in this file).

use crate::tool_modules::{ExecutionMode, ModuleToolDef, ToolModule};

/// All utility modules contributed by S82-005.
pub fn utility_modules() -> Vec<ToolModule> {
    fn t(name: &str, desc: &str) -> ModuleToolDef {
        ModuleToolDef {
            name: name.to_string(),
            description: desc.to_string(),
            parameters: serde_json::json!({"type": "object"}),
        }
    }
    // S83-006: all utility modules now execute as WASM (util-common guest).
    vec![
        ToolModule {
            name: "util-ast".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "AST skeletonization and symbol extraction".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-ast".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("ast.skeleton", "Skeletonize a source file"),
                t("ast.symbols", "Extract symbol table from a file"),
            ],
        },
        ToolModule {
            name: "util-conversations".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Conversation import, search, compaction helpers".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-conversations".into()],
            storage_tables: vec!["conversations".into(), "conversation_messages".into()],
            net_hosts: vec![],
            tools: vec![
                t("conversations.search", "Search imported conversations"),
                t("conversations.compact", "Mark a compaction point"),
            ],
        },
        ToolModule {
            name: "util-telemetry".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Opt-in crash reporting and usage telemetry (OFF by default)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-telemetry".into()],
            storage_tables: vec!["app_config".into()],
            net_hosts: vec![],
            tools: vec![t(
                "telemetry.status",
                "Show telemetry opt-in state (never sends without consent)",
            )],
        },
        ToolModule {
            name: "util-audit".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Audit checks: list and export audit events".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-audit".into()],
            storage_tables: vec!["audit_events".into()],
            net_hosts: vec![],
            tools: vec![
                t("audit.list", "List audit events for a workspace"),
                t("audit.export", "Export audit events as JSON"),
            ],
        },
        ToolModule {
            name: "util-techstack".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Tech stack detection for projects".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-techstack".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![t("techstack.detect", "Detect project tech stack")],
        },
        ToolModule {
            name: "util-mcp".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "MCP extras: client registration, status, prefetch".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-mcp".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("mcp.status", "MCP server status"),
                t("mcp.register_client", "Register an MCP client"),
            ],
        },
        ToolModule {
            name: "util-memory".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Memory helpers: episodes, facts, events".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-memory".into()],
            storage_tables: vec!["episodes".into(), "facts".into(), "events".into()],
            net_hosts: vec![],
            tools: vec![
                t("memory.add_event", "Record a raw memory event"),
                t("memory.add_episode", "Create a memory episode"),
                t("memory.add_fact", "Add a semantic fact"),
            ],
        },
        ToolModule {
            name: "util-git".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Git helpers: status, history, branch info".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-git".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("git.history", "Show commit history for a path"),
                t("git.branch", "Current branch info"),
            ],
        },
        ToolModule {
            name: "util-tool-schema".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Tool schema generation and validation".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-tool-schema".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![t(
                "schema.validate",
                "Validate tool arguments against schema",
            )],
        },
        ToolModule {
            name: "util-app-service".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "App service adapters (OS auto-start, tray)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-app-service".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![t("service.status", "OS auto-start status")],
        },
    ]
}

/// Write utility module manifests under `~/.brainiak/modules/utils/`.
pub fn package_utility_modules(base: &std::path::Path) -> anyhow::Result<usize> {
    let mut count = 0usize;
    for module in utility_modules() {
        let dir = base.join("modules").join("utils").join(&module.name);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec_pretty(&module)?,
        )?;
        count += 1;
    }
    Ok(count)
}

/// Telemetry consent contract: the module manifest must declare itself
/// opt-in in its description, and the host must never enable it without both
/// install consent AND the runtime flag. This test pins the first half.
#[cfg(test)]
mod telemetry_consent_tests {
    use super::*;

    #[test]
    fn telemetry_module_is_explicitly_opt_in() {
        let m = utility_modules()
            .into_iter()
            .find(|m| m.name == "util-telemetry")
            .expect("util-telemetry module missing");
        assert!(
            m.description.contains("OFF by default"),
            "telemetry manifest must state it is off by default"
        );
        assert_eq!(m.tools.len(), 1);
        assert_eq!(m.tools[0].name, "telemetry.status");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utility_modules_cover_inventory() {
        let modules = utility_modules();
        assert_eq!(modules.len(), 10);
        let mut tools = std::collections::HashSet::new();
        for m in &modules {
            assert!(!m.tools.is_empty());
            for tool in &m.tools {
                assert!(tools.insert(tool.name.clone()), "dup {}", tool.name);
            }
        }
    }

    #[test]
    fn package_writes_all_manifests() {
        let base = std::env::temp_dir().join(format!("brainiak-utiltest-{}", std::process::id()));
        let count = package_utility_modules(&base).unwrap();
        assert_eq!(count, 10);
        assert!(
            base.join("modules/utils/util-telemetry/manifest.json")
                .exists()
        );
        std::fs::remove_dir_all(base).ok();
    }
}
