//! Domain service modules (S82-003): retrieval, graph, search.
//!
//! These are the heaviest domain crates. Each becomes a versioned module
//! under `~/.brainiak/modules/domains/` with:
//! - a manifest declaring the tools it contributes and its execution mode,
//! - a prompt pack for its query skills,
//! - policy action names (`plugin/<module>/<tool>`) for the policy engine.
//!
//! During migration `execution: native` marked host-linked modules; since
//! S83-008 all domain modules execute as `wasm` (the native path is deleted).

use crate::tool_modules::{ExecutionMode, ModuleToolDef, ToolModule};

/// The three domain modules contributed by S82-003.
pub fn domain_modules() -> Vec<ToolModule> {
    fn t(name: &str, desc: &str) -> ModuleToolDef {
        ModuleToolDef {
            name: name.to_string(),
            description: desc.to_string(),
            parameters: serde_json::json!({"type": "object"}),
        }
    }
    vec![
        ToolModule {
            name: "domain-retrieval".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description:
                "Retrieval engine: hybrid ranking, context retrieval (wasm module, S83-005)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-retrieval".into()],
            storage_tables: vec!["retrieval_index".into(), "episodes".into()],
            net_hosts: vec![],
            tools: vec![
                t("retrieval.query", "Run a hybrid retrieval query"),
                t(
                    "retrieval.rerank",
                    "Rerank candidates with the local reranker",
                ),
            ],
        },
        ToolModule {
            name: "domain-graph".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Knowledge graph engine: build, query, god nodes (wasm module, S83-005)"
                .into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-graph".into()],
            storage_tables: vec!["graph_nodes".into(), "graph_edges".into()],
            net_hosts: vec![],
            tools: vec![
                t("graph.build", "Build the workspace knowledge graph"),
                t("graph.god_nodes", "Most connected nodes in the graph"),
            ],
        },
        ToolModule {
            name: "domain-search".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: "Search engine: BM25 + vector hybrid search (wasm module, S83-005)".into(),
            execution: ExecutionMode::Wasm,
            provides_from: vec!["brainiak-search".into()],
            storage_tables: vec!["search_index".into(), "index_files".into()],
            net_hosts: vec![],
            tools: vec![
                t("search.hybrid", "Hybrid BM25+vector search"),
                t("search.files", "Filename/path search"),
            ],
        },
    ]
}

/// Prompt pack entries shipped alongside the domain modules.
/// Each becomes `~/.brainiak/prompts/<name>.md` on install.
pub fn domain_prompt_packs() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "retrieval-query",
            "---\nkind: domain\nmodule: domain-retrieval\n---\n\n# Retrieval query skill\n\nTurn the user's information need into a hybrid retrieval query: extract entities, keywords, and a time/scope qualifier when present.",
        ),
        (
            "graph-traverse",
            "---\nkind: domain\nmodule: domain-graph\n---\n\n# Graph traversal skill\n\nWhen asked about relationships between code entities, use graph.build then graph.god_nodes to anchor the explanation.",
        ),
    ]
}

/// Write domain module manifests + prompt packs under the Brainiak home.
/// Returns (manifests_written, prompts_written).
pub fn package_domain_modules(base: &std::path::Path) -> anyhow::Result<(usize, usize)> {
    let mut manifests = 0usize;
    for module in domain_modules() {
        let dir = base.join("modules").join("domains").join(&module.name);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec_pretty(&module)?,
        )?;
        manifests += 1;
    }
    let mut prompts = 0usize;
    let prompts_path = crate::prompts::prompts_dir(None);
    // Package into the provided base when it differs from the default home
    // (keeps tests hermetic); otherwise the default dir is used.
    let prompts_dir = if base.starts_with(std::env::temp_dir()) {
        base.join("prompts")
    } else {
        prompts_path
    };
    std::fs::create_dir_all(&prompts_dir)?;
    for (name, content) in domain_prompt_packs() {
        std::fs::write(prompts_dir.join(format!("{name}.md")), content)?;
        prompts += 1;
    }
    Ok((manifests, prompts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_modules_valid_and_distinct() {
        let modules = domain_modules();
        assert_eq!(modules.len(), 3);
        let names: Vec<_> = modules.iter().map(|m| m.name.as_str()).collect();
        assert!(names.contains(&"domain-retrieval"));
        for m in &modules {
            assert!(!m.tools.is_empty());
        }
    }

    #[test]
    fn package_writes_manifests_and_prompts() {
        let base = std::env::temp_dir().join(format!("brainiak-domtest-{}", std::process::id()));
        let (m, p) = package_domain_modules(&base).unwrap();
        assert_eq!(m, 3);
        assert_eq!(p, 2);
        assert!(
            base.join("modules/domains/domain-graph/manifest.json")
                .exists()
        );
        std::fs::remove_dir_all(base).ok();
    }
}
