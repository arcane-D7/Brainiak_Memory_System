//! Module packaging for the 25 ToolRegistry tools (S82-002, cut over S83-008).
//!
//! Every tool is an installable **module**: a `manifest.json` under
//! `~/.brainiak/modules/tools/<group>/` describing the tools it provides,
//! their JSON Schemas, and the WASM execution mode. All tools execute in
//! the extism sandbox — there is no native execution path left.

use serde::{Deserialize, Serialize};

/// How a module's tools are executed. Only `wasm` remains (S83-008 cutover:
/// the native migration path was deleted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    /// Executed in the WASM sandbox (the only mode).
    Wasm,
}

/// One tool inside a module manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleToolDef {
    pub name: String,
    pub description: String,
    /// JSON Schema for the tool arguments.
    pub parameters: serde_json::Value,
}

/// A tool module: a group of related tools shipped and consented together.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolModule {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// `native` during migration, `wasm` after the S82-010 cutover.
    pub execution: ExecutionMode,
    /// Workspace crates this module maps to (informational; used by the
    /// boundary guard to verify the module is not linked after cutover).
    #[serde(default)]
    pub provides_from: Vec<String>,
    /// SQLite tables the module's storage queries may touch (S87-004).
    /// Injected as `storage_tables` in the request envelope; the bridge
    /// denies queries against non-listed tables.
    #[serde(default)]
    pub storage_tables: Vec<String>,
    /// Hosts the module's egress may reach (S87-004/S85-002). Injected as
    /// `net_hosts` in the request envelope.
    #[serde(default)]
    pub net_hosts: Vec<String>,
    pub tools: Vec<ModuleToolDef>,
}

impl ToolModule {
    pub fn parse(json: &str) -> anyhow::Result<Self> {
        let m: Self = serde_json::from_str(json)?;
        if m.name.is_empty() {
            anyhow::bail!("module name is empty");
        }
        if m.tools.is_empty() {
            anyhow::bail!("module '{}' declares no tools", m.name);
        }
        Ok(m)
    }

    /// The canonical manifest path under the Brainiak home.
    pub fn manifest_path(base: &std::path::Path, name: &str) -> std::path::PathBuf {
        base.join("modules")
            .join("tools")
            .join(name)
            .join("manifest.json")
    }
}

/// The 25 public tools grouped into installable modules.
///
/// Groups follow the existing tool families so consent is coarse-grained but
/// meaningful: file operations, search, memory, graph, code, and system.
pub fn builtin_tool_modules() -> Vec<ToolModule> {
    fn t(name: &str, desc: &str) -> ModuleToolDef {
        ModuleToolDef {
            name: name.to_string(),
            description: desc.to_string(),
            parameters: serde_json::json!({"type": "object"}),
        }
    }
    vec![
        ToolModule {
            name: "core-files".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Workspace file operations: read, write, patch, list (wasm module, S83-002)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-tools".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("read_file", "Read a file from the workspace"),
                t("write_file", "Write a file in the workspace"),
                t("preview_patch", "Preview a unified diff patch"),
                t("apply_patch", "Apply a unified diff patch"),
                t("list_directory", "List directory entries"),
            ],
        },
        ToolModule {
            name: "core-search".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Code and memory search: BM25 file search, symbol search, memory search (wasm module, S83-002)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-search".into(), "brainiak-retrieval".into()],
            storage_tables: vec!["index_files".into(), "episodes".into(), "symbols".into()],
            net_hosts: vec![],
            tools: vec![
                t("search_workspace", "BM25 search across workspace files"),
                t("search_workspace_memory", "Search workspace memory episodes/facts"),
                t("search_global_knowledge", "Search across all workspaces"),
                t("search_symbols", "Search indexed symbols"),
            ],
        },
        ToolModule {
            name: "core-index".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Indexing and AST: rebuild index, skeletonize, symbol skeleton (wasm module, S83-003)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-indexer".into(), "brainiak-ast".into()],
            storage_tables: vec!["index_files".into(), "symbols".into(), "tasks".into()],
            net_hosts: vec![],
            tools: vec![
                t("rebuild_index", "Rebuild the workspace index"),
                t("skeletonize_file", "Extract a code skeleton from a file"),
                t("symbol_skeleton", "Extract one symbol's skeleton"),
            ],
        },
        ToolModule {
            name: "core-graph".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Knowledge graph: build, traverse, export (wasm module, S83-003)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-graph".into()],
            storage_tables: vec!["graph_nodes".into(), "graph_edges".into()],
            net_hosts: vec![],
            tools: vec![
                t("build_graph", "Build the workspace knowledge graph"),
                t("graph_traverse", "Traverse graph edges from a node"),
                t("export_graph", "Export the graph as JSON"),
            ],
        },
        ToolModule {
            name: "core-context".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Context packing and task management (wasm module, S83-003)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-tools".into()],
            storage_tables: vec!["episodes".into(), "index_files".into(), "tasks".into()],
            net_hosts: vec![],
            tools: vec![
                t("prepare_context_pack", "Build a token-budgeted context pack"),
                t("create_task", "Create a tracked task"),
                t("update_task_status", "Update task status"),
            ],
        },
        ToolModule {
            name: "core-system".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "System-touching tools: terminal, git, backup hooks (wasm module, S83-004; exec allowlist enforced host-side)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-terminal".into(), "brainiak-git".into()],
            storage_tables: vec![],
            net_hosts: vec![],
            tools: vec![
                t("run_terminal_command", "Run a shell command in the workspace"),
                t("git_status", "Show git status for the workspace"),
                t("backup_workspace", "Run a workspace backup"),
            ],
        },
    ]
}

/// Serialize all builtin modules to `~/.brainiak/modules/tools/`.
/// Returns the number of manifests written.
pub fn package_builtin_modules(base: &std::path::Path) -> anyhow::Result<usize> {
    let mut count = 0usize;
    for module in builtin_tool_modules() {
        let dir = base.join("modules").join("tools").join(&module.name);
        std::fs::create_dir_all(&dir)?;
        let json = serde_json::to_vec_pretty(&module)?;
        std::fs::write(dir.join("manifest.json"), json)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_modules_are_valid() {
        let modules = builtin_tool_modules();
        assert!(!modules.is_empty());
        let mut names = std::collections::HashSet::new();
        let mut tool_names = std::collections::HashSet::new();
        for m in &modules {
            assert!(!m.tools.is_empty(), "{} has no tools", m.name);
            assert!(names.insert(m.name.clone()), "duplicate module {}", m.name);
            for tool in &m.tools {
                assert!(
                    tool_names.insert(tool.name.clone()),
                    "duplicate tool {} across modules",
                    tool.name
                );
            }
        }
        // The union must cover the classic public tool surface.
        for expected in [
            "search_workspace",
            "read_file",
            "write_file",
            "prepare_context_pack",
            "run_terminal_command",
        ] {
            assert!(tool_names.contains(expected), "missing tool {expected}");
        }
    }

    #[test]
    fn package_writes_manifests() {
        let base = std::env::temp_dir().join(format!("brainiak-modtest-{}", std::process::id()));
        let count = package_builtin_modules(&base).unwrap();
        assert_eq!(count, builtin_tool_modules().len());
        let path = ToolModule::manifest_path(&base, "core-search");
        let raw = std::fs::read_to_string(path).unwrap();
        let m = ToolModule::parse(&raw).unwrap();
        assert_eq!(m.name, "core-search");
        // S83-002: core-search is the first module flipped to wasm execution.
        assert_eq!(m.execution, ExecutionMode::Wasm);
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn roundtrip_manifest() {
        let m = &builtin_tool_modules()[0];
        let json = serde_json::to_string(m).unwrap();
        let parsed = ToolModule::parse(&json).unwrap();
        assert_eq!(parsed.name, m.name);
        assert_eq!(parsed.tools.len(), m.tools.len());
    }
}
