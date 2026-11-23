/// Workspace Knowledge Graph — Graphify-inspired
///
/// Builds a structured graph from indexer output + memory graph so agents
/// can orient themselves in a workspace without exhaustive file scanning.
use brainiak_core::{EvidenceLevel, GraphEdgeKind, GraphNodeKind};
use brainiak_indexer::IndexOutput;
use brainiak_memory::MemoryGraph;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Graph node / edge types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub workspace_id: String,
    pub kind: GraphNodeKind,
    pub label: String,
    /// Filesystem path if applicable.
    pub path: Option<String>,
    pub evidence_level: EvidenceLevel,
    pub metadata: serde_json::Value,
}

impl GraphNode {
    fn new(
        workspace_id: &str,
        kind: GraphNodeKind,
        label: &str,
        path: Option<String>,
        evidence: EvidenceLevel,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            workspace_id: workspace_id.to_string(),
            kind,
            label: label.to_string(),
            path,
            evidence_level: evidence,
            metadata: serde_json::Value::Null,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub workspace_id: String,
    pub source_id: String,
    pub target_id: String,
    pub kind: GraphEdgeKind,
    pub weight: f64,
    pub metadata: serde_json::Value,
}

impl GraphEdge {
    fn new(
        workspace_id: &str,
        source_id: &str,
        target_id: &str,
        kind: GraphEdgeKind,
        weight: f64,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            workspace_id: workspace_id.to_string(),
            source_id: source_id.to_string(),
            target_id: target_id.to_string(),
            kind,
            weight,
            metadata: serde_json::Value::Null,
        }
    }
}

// ---------------------------------------------------------------------------
// WorkspaceGraph
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceGraph {
    pub workspace_id: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

impl WorkspaceGraph {
    fn add_node(&mut self, node: GraphNode) -> String {
        let id = node.id.clone();
        self.nodes.push(node);
        id
    }

    fn add_edge(&mut self, edge: GraphEdge) {
        self.edges.push(edge);
    }

    fn node_id_for_label(&self, label: &str) -> Option<&str> {
        self.nodes
            .iter()
            .find(|n| n.label == label)
            .map(|n| n.id.as_str())
    }
}

// ---------------------------------------------------------------------------
// Build from indexer output
// ---------------------------------------------------------------------------

pub fn graph_from_index(workspace_id: &str, index: &IndexOutput) -> WorkspaceGraph {
    let mut graph = WorkspaceGraph {
        workspace_id: workspace_id.to_string(),
        ..Default::default()
    };

    // Workspace root node
    let ws_node_id = graph.add_node(GraphNode::new(
        workspace_id,
        GraphNodeKind::Workspace,
        workspace_id,
        None,
        EvidenceLevel::Extracted,
    ));

    // File nodes
    for file in &index.files {
        let file_node_id = graph.add_node(GraphNode::new(
            workspace_id,
            GraphNodeKind::File,
            file,
            Some(file.clone()),
            EvidenceLevel::Extracted,
        ));
        graph.add_edge(GraphEdge::new(
            workspace_id,
            &ws_node_id,
            &file_node_id,
            GraphEdgeKind::Contains,
            1.0,
        ));
    }

    // Symbol nodes + File→Symbol edges
    for sym in &index.symbols {
        let sym_label = format!("{}::{}", sym.file, sym.name);
        let sym_node_id = graph.add_node(GraphNode::new(
            workspace_id,
            GraphNodeKind::Symbol,
            &sym_label,
            Some(sym.file.clone()),
            EvidenceLevel::Extracted,
        ));

        if let Some(file_node_id) = graph.node_id_for_label(&sym.file).map(|s| s.to_string()) {
            graph.add_edge(GraphEdge::new(
                workspace_id,
                &file_node_id,
                &sym_node_id,
                GraphEdgeKind::Exports,
                1.0,
            ));
        }
    }

    // Import/dep edges
    for (source_file, deps) in &index.import_graph {
        let source_id = graph.node_id_for_label(source_file).map(|s| s.to_string());
        for dep in deps {
            let target_id = graph.node_id_for_label(dep).map(|s| s.to_string());
            if let (Some(src), Some(tgt)) = (source_id.clone(), target_id) {
                graph.add_edge(GraphEdge::new(
                    workspace_id,
                    &src,
                    &tgt,
                    GraphEdgeKind::Imports,
                    0.8,
                ));
            }
        }
    }

    // Test → target edges (heuristic)
    for test_path in &index.tests {
        let test_id = graph.node_id_for_label(test_path).map(|s| s.to_string());
        if test_id.is_none() {
            continue;
        }
        // Guess target: strip .test.ts / .spec.ts
        let target_guess = test_path
            .replace(".test.ts", ".ts")
            .replace(".spec.ts", ".ts")
            .replace(".test.tsx", ".tsx")
            .replace(".spec.tsx", ".tsx");
        let target_id = graph
            .node_id_for_label(&target_guess)
            .map(|s| s.to_string());
        if let (Some(t), Some(tgt)) = (test_id, target_id) {
            graph.add_edge(GraphEdge::new(
                workspace_id,
                &t,
                &tgt,
                GraphEdgeKind::Tests,
                1.0,
            ));
        }
    }

    graph
}

// ---------------------------------------------------------------------------
// Build from memory graph
// ---------------------------------------------------------------------------

pub fn graph_from_memory(workspace_id: &str, memory: &MemoryGraph) -> WorkspaceGraph {
    let mut graph = WorkspaceGraph {
        workspace_id: workspace_id.to_string(),
        ..Default::default()
    };

    // Theme nodes
    for theme in &memory.themes {
        graph.add_node(GraphNode {
            id: theme.id.clone(),
            workspace_id: workspace_id.to_string(),
            kind: GraphNodeKind::Theme,
            label: theme.name.clone(),
            path: None,
            evidence_level: EvidenceLevel::Inferred,
            metadata: serde_json::json!({"summary": theme.summary}),
        });
    }

    // Episode nodes + Episode→Theme edges
    for ep in &memory.raw_events {
        let node_id = graph.add_node(GraphNode {
            id: ep.id.clone(),
            workspace_id: workspace_id.to_string(),
            kind: GraphNodeKind::Episode,
            label: format!("event:{}", ep.event_type),
            path: None,
            evidence_level: EvidenceLevel::Extracted,
            metadata: serde_json::json!({"source": ep.source}),
        });
        let _ = node_id; // used in edge below
    }

    for ep in &memory.episodes {
        let ep_node_id = graph.add_node(GraphNode {
            id: ep.id.clone(),
            workspace_id: workspace_id.to_string(),
            kind: GraphNodeKind::Episode,
            label: ep.title.clone(),
            path: None,
            evidence_level: EvidenceLevel::Inferred,
            metadata: serde_json::json!({"summary": ep.summary}),
        });

        for theme_name in &ep.themes {
            if let Some(theme_id) = graph.node_id_for_label(theme_name).map(|s| s.to_string()) {
                graph.add_edge(GraphEdge::new(
                    workspace_id,
                    &ep_node_id,
                    &theme_id,
                    GraphEdgeKind::MentionsTheme,
                    1.0,
                ));
            }
        }
    }

    // Fact nodes + Fact→Theme edges
    for fact in &memory.facts {
        let fact_node_id = graph.add_node(GraphNode {
            id: fact.id.clone(),
            workspace_id: workspace_id.to_string(),
            kind: GraphNodeKind::Fact,
            label: fact.fact.chars().take(80).collect(),
            path: None,
            evidence_level: EvidenceLevel::Inferred,
            metadata: serde_json::json!({"confidence": fact.confidence}),
        });

        for theme_name in &fact.themes {
            if let Some(theme_id) = graph.node_id_for_label(theme_name).map(|s| s.to_string()) {
                graph.add_edge(GraphEdge::new(
                    workspace_id,
                    &fact_node_id,
                    &theme_id,
                    GraphEdgeKind::BelongsToTheme,
                    1.0,
                ));
            }
        }
    }

    graph
}

// ---------------------------------------------------------------------------
// Build full graph = index + memory
// ---------------------------------------------------------------------------

pub fn build_workspace_graph(
    workspace_id: &str,
    index: &IndexOutput,
    memory: &MemoryGraph,
) -> WorkspaceGraph {
    let mut graph = graph_from_index(workspace_id, index);
    let mem_graph = graph_from_memory(workspace_id, memory);

    graph.nodes.extend(mem_graph.nodes);
    graph.edges.extend(mem_graph.edges);
    graph
}

// ---------------------------------------------------------------------------
// Analysis helpers
// ---------------------------------------------------------------------------

/// Returns the `limit` nodes with the most edges (in + out) — "God nodes".
pub fn find_god_nodes(graph: &WorkspaceGraph, limit: usize) -> Vec<&GraphNode> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for edge in &graph.edges {
        *counts.entry(edge.source_id.as_str()).or_insert(0) += 1;
        *counts.entry(edge.target_id.as_str()).or_insert(0) += 1;
    }

    let mut nodes_with_counts: Vec<(usize, &GraphNode)> = graph
        .nodes
        .iter()
        .map(|n| (*counts.get(n.id.as_str()).unwrap_or(&0), n))
        .collect();

    nodes_with_counts.sort_by_key(|k| std::cmp::Reverse(k.0));
    nodes_with_counts
        .into_iter()
        .take(limit)
        .map(|(_, n)| n)
        .collect()
}

/// Finds nodes whose label or path contains any token from `query`.
pub fn find_related_nodes<'a>(
    graph: &'a WorkspaceGraph,
    query: &str,
    limit: usize,
) -> Vec<&'a GraphNode> {
    let tokens: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    graph
        .nodes
        .iter()
        .filter(|n| {
            let label_lower = n.label.to_lowercase();
            let path_lower = n.path.as_deref().unwrap_or("").to_lowercase();
            tokens
                .iter()
                .any(|t| label_lower.contains(t.as_str()) || path_lower.contains(t.as_str()))
        })
        .take(limit)
        .collect()
}

// ---------------------------------------------------------------------------
// Generate workspace AGENT_REPORT
// ---------------------------------------------------------------------------

pub fn generate_agent_report(graph: &WorkspaceGraph) -> String {
    let god_nodes = find_god_nodes(graph, 10);
    let files: Vec<_> = graph
        .nodes
        .iter()
        .filter(|n| n.kind == GraphNodeKind::File)
        .collect();
    let themes: Vec<_> = graph
        .nodes
        .iter()
        .filter(|n| n.kind == GraphNodeKind::Theme)
        .collect();
    let tests: Vec<_> = graph
        .nodes
        .iter()
        .filter(|n| {
            n.path
                .as_deref()
                .map(|p| p.contains(".test.") || p.contains(".spec."))
                .unwrap_or(false)
        })
        .collect();

    let mut lines = Vec::new();
    lines.push(format!(
        "# Brainiak Agent Report\n\nWorkspace: `{}`\n\nGenerated: {}\n",
        graph.workspace_id,
        Utc::now().to_rfc3339()
    ));
    lines.push(format!("## Summary\n\n- **Nodes:** {}\n- **Edges:** {}\n- **Files:** {}\n- **Themes:** {}\n- **Test files:** {}\n",
        graph.nodes.len(), graph.edges.len(), files.len(), themes.len(), tests.len()));

    if !themes.is_empty() {
        lines.push("## Top Themes\n".to_string());
        for t in themes.iter().take(10) {
            lines.push(format!("- `{}`", t.label));
        }
        lines.push(String::new());
    }

    if !god_nodes.is_empty() {
        lines.push("## God Nodes (Most Connected)\n".to_string());
        for n in &god_nodes {
            lines.push(format!("- `{}` ({:?})", n.label, n.kind));
        }
        lines.push(String::new());
    }

    if !tests.is_empty() {
        lines.push("## Test Entrypoints\n".to_string());
        for t in tests.iter().take(20) {
            lines.push(format!("- `{}`", t.path.as_deref().unwrap_or(&t.label)));
        }
        lines.push(String::new());
    }

    lines.push("## Recommended MCP Flow\n\n1. `get_workspace_orientation` — get themes and god nodes\n2. `prepare_context_pack` — get relevant context for task\n3. `find_symbol` — locate specific symbols\n4. `get_related_tests` — find tests to run before merging\n".to_string());

    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Export to JSON
// ---------------------------------------------------------------------------

pub fn export_graph_json(graph: &WorkspaceGraph) -> serde_json::Value {
    serde_json::json!({
        "workspace_id": graph.workspace_id,
        "node_count": graph.nodes.len(),
        "edge_count": graph.edges.len(),
        "nodes": graph.nodes,
        "edges": graph.edges,
    })
}

// ---------------------------------------------------------------------------
// XCR-6203: Cross-crate reference graph
// ---------------------------------------------------------------------------

/// A reference that crosses crate boundaries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossCrateReference {
    /// The symbol being referenced.
    pub symbol: String,
    /// The crate that defines the symbol.
    pub defining_crate: String,
    /// The file in the defining crate.
    pub defining_file: String,
    /// The line number of the definition.
    pub defining_line: usize,
    /// The crate that references the symbol.
    pub referencing_crate: String,
    /// The file in the referencing crate.
    pub referencing_file: String,
    /// The line number of the reference.
    pub referencing_line: usize,
    /// The kind of reference (definition, reference, import).
    pub kind: String,
}

/// Find symbol references across multiple crate indexes.
///
/// This function takes a symbol name and a list of (crate_name, IndexOutput)
/// pairs, and finds all references to the symbol across all crates.
/// References in crate B to symbols defined in crate A are included.
///
/// # Arguments
/// * `symbol_name` - The symbol to search for
/// * `crate_indexes` - Slice of (crate_name, IndexOutput) tuples
///
/// # Returns
/// A list of CrossCrateReference entries.
pub fn cross_crate_references(
    symbol_name: &str,
    crate_indexes: &[(&str, &IndexOutput)],
) -> Vec<CrossCrateReference> {
    let mut results = Vec::new();

    // First pass: find all defining files across all crates
    let mut definitions: Vec<(String, String, String, usize)> = Vec::new(); // (crate, file, symbol_name, line)
    for (crate_name, index) in crate_indexes {
        for sym in &index.symbols {
            if sym.name == symbol_name {
                definitions.push((
                    crate_name.to_string(),
                    sym.file.clone(),
                    sym.name.clone(),
                    sym.line,
                ));
            }
        }
    }

    // Second pass: find references in all crates
    for (crate_name, index) in crate_indexes {
        // Check import graph for cross-crate imports
        for (source_file, deps) in &index.import_graph {
            for dep in deps {
                // Check if this dep references a file from another crate
                for (def_crate, def_file, _def_sym, def_line) in &definitions {
                    if dep == def_file || dep.ends_with(def_file) {
                        results.push(CrossCrateReference {
                            symbol: symbol_name.to_string(),
                            defining_crate: def_crate.clone(),
                            defining_file: def_file.clone(),
                            defining_line: *def_line,
                            referencing_crate: crate_name.to_string(),
                            referencing_file: source_file.clone(),
                            referencing_line: 0, // Line not available from import graph
                            kind: "import".to_string(),
                        });
                    }
                }
            }
        }

        // Check for text-based references (word-boundary matches)
        for sym in &index.symbols {
            if sym.name == symbol_name {
                // This is a definition in this crate
                let is_cross_crate = definitions
                    .iter()
                    .any(|(dc, _, _, _)| dc.as_str() != *crate_name);
                if is_cross_crate {
                    // This crate also defines the symbol — could be a re-export
                    results.push(CrossCrateReference {
                        symbol: symbol_name.to_string(),
                        defining_crate: crate_name.to_string(),
                        defining_file: sym.file.clone(),
                        defining_line: sym.line,
                        referencing_crate: crate_name.to_string(),
                        referencing_file: sym.file.clone(),
                        referencing_line: sym.line,
                        kind: "definition".to_string(),
                    });
                }
            }
        }
    }

    results
}

/// Build a cross-crate dependency graph from multiple crate indexes.
///
/// Creates edges between crates that have import dependencies.
pub fn cross_crate_dependency_graph(
    crate_indexes: &[(&str, &IndexOutput)],
) -> Vec<(String, String, usize)> {
    let mut deps: Vec<(String, String, usize)> = Vec::new();

    for (source_crate, source_index) in crate_indexes {
        for imported_files in source_index.import_graph.values() {
            for imported in imported_files {
                // Check if this imported file belongs to another crate
                for (target_crate, target_index) in crate_indexes {
                    if source_crate == target_crate {
                        continue; // Skip same-crate
                    }
                    if target_index
                        .files
                        .iter()
                        .any(|f| f == imported || f.ends_with(imported))
                    {
                        // Check if we already have this dependency
                        let src_str = source_crate.to_string();
                        let tgt_str = target_crate.to_string();
                        if let Some(entry) = deps
                            .iter_mut()
                            .find(|(s, t, _)| *s == src_str && *t == tgt_str)
                        {
                            entry.2 += 1;
                        } else {
                            deps.push((src_str, tgt_str, 1));
                        }
                    }
                }
            }
        }
    }

    deps
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_indexer::{IndexOutput, SymbolInfo};

    fn sample_index() -> IndexOutput {
        let mut idx = IndexOutput {
            files: vec!["src/main.rs".to_string(), "src/lib.rs".to_string()],
            symbols: vec![SymbolInfo {
                name: "main".to_string(),
                kind: "function".to_string(),
                file: "src/main.rs".to_string(),
                line: 1,
                exported: true,
            }],
            ..Default::default()
        };
        idx.import_graph
            .insert("src/main.rs".to_string(), vec!["src/lib.rs".to_string()]);
        idx
    }

    #[test]
    fn test_graph_from_index_nodes() {
        let idx = sample_index();
        let graph = graph_from_index("ws1", &idx);
        let file_nodes: Vec<_> = graph
            .nodes
            .iter()
            .filter(|n| n.kind == GraphNodeKind::File)
            .collect();
        assert_eq!(file_nodes.len(), 2);
    }

    #[test]
    fn test_find_god_nodes() {
        let idx = sample_index();
        let graph = graph_from_index("ws1", &idx);
        let gods = find_god_nodes(&graph, 5);
        assert!(!gods.is_empty());
    }

    #[test]
    fn test_find_related_nodes() {
        let idx = sample_index();
        let graph = graph_from_index("ws1", &idx);
        let found = find_related_nodes(&graph, "main", 10);
        assert!(!found.is_empty());
    }

    #[test]
    fn test_generate_report_contains_workspace() {
        let idx = sample_index();
        let memory = MemoryGraph::default();
        let graph = build_workspace_graph("ws-test", &idx, &memory);
        let report = generate_agent_report(&graph);
        assert!(report.contains("ws-test"));
    }

    // ── XCR-6203: Cross-crate reference graph tests ────────────────────

    fn make_crate_index(
        crate_name: &str,
        files: Vec<&str>,
        symbols: Vec<(&str, &str, usize)>,
        imports: Vec<(&str, Vec<&str>)>,
    ) -> (String, IndexOutput) {
        let mut idx = IndexOutput {
            files: files.iter().map(|s| s.to_string()).collect(),
            symbols: symbols
                .iter()
                .map(|(name, file, line)| SymbolInfo {
                    name: name.to_string(),
                    kind: "function".to_string(),
                    file: file.to_string(),
                    line: *line,
                    exported: true,
                })
                .collect(),
            ..IndexOutput::default()
        };
        for (source, deps) in imports {
            idx.import_graph.insert(
                source.to_string(),
                deps.iter().map(|s| s.to_string()).collect(),
            );
        }
        (crate_name.to_string(), idx)
    }

    #[test]
    fn test_cross_crate_references_finds_cross_boundary() {
        let (crate_a_name, crate_a) = make_crate_index(
            "crate-a",
            vec!["src/lib.rs"],
            vec![("public_func", "src/lib.rs", 10)],
            vec![],
        );
        let (crate_b_name, crate_b) = make_crate_index(
            "crate-b",
            vec!["src/main.rs"],
            vec![],
            vec![("src/main.rs", vec!["src/lib.rs"])],
        );

        let crate_indexes: Vec<(&str, &IndexOutput)> =
            vec![(&crate_a_name, &crate_a), (&crate_b_name, &crate_b)];

        let refs = cross_crate_references("public_func", &crate_indexes);
        assert!(!refs.is_empty(), "Should find cross-crate references");
        // Should find that crate-b imports from crate-a
        let has_cross = refs
            .iter()
            .any(|r| r.referencing_crate == "crate-b" && r.defining_crate == "crate-a");
        assert!(has_cross, "Should find crate-b referencing crate-a");
    }

    #[test]
    fn test_cross_crate_references_no_matches() {
        let (crate_a_name, crate_a) = make_crate_index(
            "crate-a",
            vec!["src/lib.rs"],
            vec![("func_a", "src/lib.rs", 10)],
            vec![],
        );

        let crate_indexes: Vec<(&str, &IndexOutput)> = vec![(&crate_a_name, &crate_a)];
        let refs = cross_crate_references("nonexistent", &crate_indexes);
        assert!(refs.is_empty());
    }

    #[test]
    fn test_cross_crate_dependency_graph() {
        let (crate_a_name, crate_a) =
            make_crate_index("crate-a", vec!["src/lib.rs"], vec![], vec![]);
        let (crate_b_name, crate_b) = make_crate_index(
            "crate-b",
            vec!["src/main.rs"],
            vec![],
            vec![("src/main.rs", vec!["src/lib.rs"])],
        );

        let crate_indexes: Vec<(&str, &IndexOutput)> =
            vec![(&crate_a_name, &crate_a), (&crate_b_name, &crate_b)];

        let deps = cross_crate_dependency_graph(&crate_indexes);
        assert!(!deps.is_empty(), "Should find cross-crate dependencies");
        let has_dep = deps
            .iter()
            .any(|(s, t, _)| s == "crate-b" && t == "crate-a");
        assert!(has_dep, "crate-b should depend on crate-a");
    }

    #[test]
    fn test_cross_crate_dependency_graph_no_deps() {
        let (crate_a_name, crate_a) =
            make_crate_index("crate-a", vec!["src/lib.rs"], vec![], vec![]);

        let crate_indexes: Vec<(&str, &IndexOutput)> = vec![(&crate_a_name, &crate_a)];
        let deps = cross_crate_dependency_graph(&crate_indexes);
        assert!(deps.is_empty());
    }
}
