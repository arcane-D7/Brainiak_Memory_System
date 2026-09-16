//! UI view extensions (S82-008): every dashboard page becomes an
//! installable view.
//!
//! The shell keeps only the view host (router, registry, consent gate);
//! pages load from `~/.brainiak/views/`. WASM is NOT the UI vehicle —
//! views are either `declarative` (JSON panel schema rendered by the
//! shell) or `webview` (sandboxed webview, local path or https URL),
//! matching docs/plugin-abi.md §3.3.

use crate::manifest::PluginViewDef;

/// The dashboard pages migrated to view extensions. Route mirrors the
/// existing React Router paths so URLs stay stable.
pub fn builtin_views() -> Vec<(String, PluginViewDef)> {
    let pages: &[(&str, &str, &str, &str)] = &[
        ("overview", "Overview", "declarative", "pages/overview.json"),
        ("projects", "Projects", "declarative", "pages/projects.json"),
        (
            "workspaces",
            "Workspaces",
            "declarative",
            "pages/workspaces.json",
        ),
        (
            "conversations",
            "Conversations",
            "declarative",
            "pages/conversations.json",
        ),
        (
            "knowledge",
            "Knowledge",
            "declarative",
            "pages/knowledge.json",
        ),
        (
            "event-memory",
            "Event Memory",
            "declarative",
            "pages/event-memory.json",
        ),
        (
            "memory-browser",
            "Memory Browser",
            "declarative",
            "pages/memory-browser.json",
        ),
        (
            "context-pack",
            "Context Pack",
            "declarative",
            "pages/context-pack.json",
        ),
        ("graph-3d", "Graph 3D", "webview", "graph3d/index.html"),
        (
            "providers",
            "Providers",
            "declarative",
            "pages/providers.json",
        ),
        (
            "model-management",
            "Model Management",
            "declarative",
            "pages/model-management.json",
        ),
        (
            "gateway-metrics",
            "Gateway Metrics",
            "declarative",
            "pages/gateway-metrics.json",
        ),
        ("skills", "Skills", "declarative", "pages/skills.json"),
        (
            "subagents",
            "Subagents",
            "declarative",
            "pages/subagents.json",
        ),
        ("policy", "Policy", "declarative", "pages/policy.json"),
        ("security", "Security", "declarative", "pages/security.json"),
        (
            "approval-queue",
            "Approval Queue",
            "declarative",
            "pages/approval-queue.json",
        ),
        ("audit", "Audit", "declarative", "pages/audit.json"),
        ("backup", "Backup", "declarative", "pages/backup.json"),
        (
            "techstack",
            "Tech Stack",
            "declarative",
            "pages/techstack.json",
        ),
        ("settings", "Settings", "declarative", "pages/settings.json"),
    ];
    pages
        .iter()
        .map(|(id, title, kind, entry)| {
            (
                id.to_string(),
                PluginViewDef {
                    id: id.to_string(),
                    title: title.to_string(),
                    title_i18n: Default::default(),
                    route: format!("/{id}"),
                    kind: kind.to_string(),
                    entry: entry.to_string(),
                    permissions: vec![],
                    nav_sections: vec![],
                    panels: vec![],
                    bindings: vec![],
                    actions: vec![],
                    theme: Default::default(),
                },
            )
        })
        .collect()
}

/// A declarative view's panel schema (what the shell renderer consumes).
/// v2 (S88-001): adds nav contribution, multi-page composition, data
/// bindings, actions, and theme tokens. v1 fields remain for compat.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DeclarativeView {
    pub view_id: String,
    pub title: String,
    pub panels: Vec<Panel>,
    /// v2: navigation contribution (sidebar section/icon/order).
    #[serde(default)]
    pub nav: Option<NavContribution>,
    /// v2: multi-page composition (route → panels).
    #[serde(default)]
    pub pages: Vec<PageDef>,
    /// v2: REST bindings available to the view via the shell IPC bridge.
    #[serde(default)]
    pub bindings: Vec<BindingDef>,
    /// v2: actions (buttons/forms) posting back through IPC.
    #[serde(default)]
    pub actions: Vec<ActionDef>,
    /// v2: theme token overrides (Hermes dark/light).
    #[serde(default)]
    pub theme: serde_json::Value,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NavContribution {
    pub section: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_order")]
    pub order: u32,
}

fn default_order() -> u32 {
    100
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PageDef {
    pub route: String,
    pub panels: Vec<Panel>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BindingDef {
    pub endpoint: String,
    /// GET | POST | PUT | DELETE
    #[serde(default = "default_method")]
    pub method: String,
    /// Consent scope for the IPC bridge (e.g. "memory.read").
    #[serde(default)]
    pub scope: String,
}

fn default_method() -> String {
    "GET".into()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ActionDef {
    pub id: String,
    pub label: String,
    pub endpoint: String,
    #[serde(default = "default_method")]
    pub method: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Panel {
    /// text | table | stat | chart | list
    pub kind: String,
    pub title: String,
    /// REST endpoint backing the panel (host IPC bridge, consent-gated).
    #[serde(default)]
    pub source: String,
}

/// Package view manifests + declarative schemas to `~/.brainiak/views/`.
/// Returns (views, schema_files) written.
pub fn package_views(base: &std::path::Path) -> anyhow::Result<(usize, usize)> {
    let dir = base.join("views");
    std::fs::create_dir_all(&dir)?;
    let views = builtin_views();
    let manifest = serde_json::json!({
        "name": "dashboard-core",
        "version": env!("CARGO_PKG_VERSION"),
        "abi_version": crate::manifest::HOST_ABI_VERSION,
        "kind": "ui",
        "views": views.iter().map(|(_, v)| v).collect::<Vec<_>>(),
    });
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    let mut schemas = 0usize;
    for (id, v) in &views {
        if v.kind != "declarative" {
            continue;
        }
        let schema = DeclarativeView {
            view_id: id.clone(),
            title: v.title.clone(),
            panels: vec![Panel {
                kind: "stat".into(),
                title: format!("{} summary", v.title),
                source: format!("/api/v1/{id}/summary"),
            }],
            nav: Some(NavContribution {
                section: "Main".into(),
                icon: String::new(),
                order: 100,
            }),
            pages: vec![],
            bindings: vec![BindingDef {
                endpoint: format!("/api/v1/{id}/summary"),
                method: "GET".into(),
                scope: format!("{id}.read"),
            }],
            actions: vec![],
            theme: serde_json::Value::Null,
        };
        std::fs::write(
            dir.join(format!("{id}.json")),
            serde_json::to_vec_pretty(&schema)?,
        )?;
        schemas += 1;
    }
    Ok((views.len(), schemas))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_dashboard_pages_covered() {
        let views = builtin_views();
        assert_eq!(views.len(), 21, "one view per existing dashboard page");
        let mut ids = std::collections::HashSet::new();
        for (id, v) in &views {
            assert!(ids.insert(id.clone()), "dup view {id}");
            assert!(v.kind == "declarative" || v.kind == "webview");
            assert!(!v.entry.is_empty());
        }
    }

    #[test]
    fn graph3d_is_webview_others_declarative() {
        let views = builtin_views();
        let graph = views
            .iter()
            .find(|(id, _)| id == "graph-3d")
            .unwrap()
            .1
            .clone();
        assert_eq!(graph.kind, "webview");
        assert!(views.iter().filter(|(_, v)| v.kind == "webview").count() == 1);
    }

    #[test]
    fn package_writes_manifest_and_schemas() {
        let base = std::env::temp_dir().join(format!("brainiak-viewtest-{}", std::process::id()));
        let (v, s) = package_views(&base).unwrap();
        assert_eq!(v, 21);
        assert_eq!(s, 20); // all but graph-3d
        assert!(base.join("views/manifest.json").exists());
        assert!(base.join("views/overview.json").exists());
        std::fs::remove_dir_all(base).ok();
    }
}
