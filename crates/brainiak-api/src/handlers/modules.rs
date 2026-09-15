//! Modules API (S86-005): installed module inventory for the UI surfaces.

use axum::Json;
use serde::Serialize;

/// One installed module (manifest summary).
#[derive(Debug, Serialize)]
pub struct ModuleInfo {
    pub name: String,
    pub version: String,
    #[serde(rename = "execution")]
    pub execution: String,
    pub description: String,
    #[serde(rename = "abiVersion")]
    pub abi_version: u32,
    pub tools: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ModulesResponse {
    pub modules: Vec<ModuleInfo>,
    #[serde(rename = "hostAbiVersion")]
    pub host_abi_version: u32,
}

/// GET /api/v1/modules — installed module manifests by category.
pub(crate) async fn list_installed_modules(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::AppState>>,
) -> Json<ModulesResponse> {
    let base = state.base_dir.clone();
    let mut modules = Vec::new();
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
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                modules.push(ModuleInfo {
                    name: v
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("?")
                        .to_string(),
                    version: v
                        .get("version")
                        .and_then(|x| x.as_str())
                        .unwrap_or("?")
                        .to_string(),
                    execution: v
                        .pointer("/execution")
                        .map(|x| {
                            if x.is_string() {
                                x.as_str().unwrap_or("?").to_string()
                            } else {
                                serde_json::to_string(x)
                                    .unwrap_or_default()
                                    .replace('"', "")
                            }
                        })
                        .unwrap_or_else(|| "?".into()),
                    description: v
                        .get("description")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    abi_version: v
                        .get("abi_version")
                        .and_then(|x| x.as_u64())
                        .unwrap_or(1) as u32,
                    tools: v
                        .get("tools")
                        .and_then(|x| x.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|t| {
                                    t.get("name").and_then(|n| n.as_str()).map(String::from)
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
        }
    }
    modules.sort_by(|a, b| a.name.cmp(&b.name));
    Json(ModulesResponse {
        modules,
        host_abi_version: brainiak_plugins::HOST_ABI_VERSION,
    })
}
