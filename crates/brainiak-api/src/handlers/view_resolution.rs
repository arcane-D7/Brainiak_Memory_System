//! Views resolution API (S88-005): single source of truth for the shell.
//!
//! GET /api/v1/views scans the installed UI plugin manifests (ui-base,
//! settings-core, third-party), validates view entries (path traversal,
//! scheme allowlist) and returns the resolved navigation + routes the
//! shell renders. Both the desktop and the browser flow consume this.

use axum::Json;
use brainiak_plugins::{HOST_ABI_VERSION, PluginViewDef};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ResolvedView {
    pub plugin_name: String,
    pub id: String,
    pub title: String,
    #[serde(rename = "route")]
    pub route: String,
    pub kind: String,
    pub entry: String,
    #[serde(rename = "navSections")]
    pub nav_sections: Vec<ResolvedNavSection>,
    #[serde(rename = "panels")]
    pub panels: Vec<ResolvedPanel>,
    #[serde(rename = "bindings")]
    pub bindings: Vec<ResolvedBinding>,
    #[serde(rename = "actions")]
    pub actions: Vec<ResolvedAction>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ResolvedNavSection {
    pub id: String,
    pub title: String,
    pub entries: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ResolvedPanel {
    pub kind: String,
    pub title: String,
    pub source: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct ResolvedBinding {
    pub name: String,
    pub endpoint: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct ResolvedAction {
    pub id: String,
    pub label: String,
    pub endpoint: String,
}

#[derive(Debug, Serialize)]
pub struct ViewsResponse {
    #[serde(rename = "hostAbiVersion")]
    pub host_abi_version: u32,
    #[serde(rename = "pluginName")]
    pub plugin_name: String,
    pub views: Vec<ResolvedView>,
}

/// Hardening: a view entry must be a relative path inside the plugin dir
/// (declarative) or a local relative path / https URL (webview).
fn validate_entry(kind: &str, entry: &str) -> bool {
    if entry.contains("..") || entry.starts_with('/') || entry.starts_with('\\') {
        return false;
    }
    match kind {
        "declarative" => !entry.contains("://"),
        "webview" => !entry.contains("://") || entry.starts_with("https://"),
        _ => false,
    }
}

pub(crate) async fn resolve_views(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::AppState>>,
) -> Json<ViewsResponse> {
    let base = state.base_dir.clone();
    let mut views = Vec::new();
    // Scan UI plugin dirs for manifests contributing views.
    for rel in [
        "modules/tools",
        "modules/domains",
        "modules/utils",
        "modules/agents",
    ] {
        let dir = base.join(rel);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let manifest_path = entry.path().join("manifest.json");
            let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
                continue;
            };
            let v: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let Some(views_arr) = v.get("views").and_then(|x| x.as_array()) else {
                continue;
            };
            let plugin_name = v
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("?")
                .to_string();
            for vd in views_arr {
                let view: PluginViewDef = match serde_json::from_value(vd.clone()) {
                    Ok(x) => x,
                    Err(_) => continue,
                };
                if !validate_entry(&view.kind, &view.entry) {
                    continue; // hardening: skip non-conforming entries
                }
                let resolved_entry = if view.kind == "declarative" {
                    entry.path().join(&view.entry).to_string_lossy().to_string()
                } else {
                    view.entry.clone()
                };
                views.push(ResolvedView {
                    plugin_name: plugin_name.clone(),
                    id: view.id.clone(),
                    title: view.title.clone(),
                    route: if view.route.is_empty() {
                        format!("/plugin/{}/{}", plugin_name, view.id)
                    } else {
                        view.route.clone()
                    },
                    kind: view.kind.clone(),
                    entry: resolved_entry,
                    nav_sections: view
                        .nav_sections
                        .iter()
                        .map(|s| ResolvedNavSection {
                            id: s.id.clone(),
                            title: s.title.clone(),
                            entries: s.entries.clone(),
                        })
                        .collect(),
                    panels: view
                        .panels
                        .iter()
                        .map(|p| ResolvedPanel {
                            kind: p.kind.clone(),
                            title: p.title.clone(),
                            source: p.source.clone(),
                        })
                        .collect(),
                    bindings: view
                        .bindings
                        .iter()
                        .map(|b| ResolvedBinding {
                            name: b.name.clone(),
                            endpoint: b.endpoint.clone(),
                        })
                        .collect(),
                    actions: view
                        .actions
                        .iter()
                        .map(|a| ResolvedAction {
                            id: a.id.clone(),
                            label: a.label.clone(),
                            endpoint: a.endpoint.clone(),
                        })
                        .collect(),
                });
            }
        }
    }
    views.sort_by(|a, b| a.route.cmp(&b.route));
    Json(ViewsResponse {
        host_abi_version: HOST_ABI_VERSION,
        plugin_name: "shell".into(),
        views,
    })
}
