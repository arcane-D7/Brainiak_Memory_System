//! Plugin manifest format (S81-001).
//!
//! Each plugin lives as `<dir>/<name>.wasm` + `<dir>/manifest.json`.
//! The manifest declares identity, provided tools, required permissions,
//! and the SHA-256 of the wasm file (integrity gate).

use serde::{Deserialize, Serialize};

/// Highest plugin ABI this host can load (S82-001, frozen in docs/plugin-abi.md).
pub const HOST_ABI_VERSION: u32 = 1;

/// Module kinds. Determines install location and loader behavior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    /// Provides tools executed in WASM.
    #[default]
    Tool,
    /// Long-running service invoked as an external process.
    Service,
    /// Contributes UI views to the shell (S82-008).
    Ui,
    /// Model provider driver (S82-007).
    Driver,
    /// Prompt/skill pack (no wasm, files only).
    Pack,
}

/// Permissions a plugin may request. Enforced at the WASM boundary
/// (S81-002) and in the policy engine (S81-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginPermission {
    /// Read files via host functions.
    FsRead,
    /// Write files via host functions.
    FsWrite,
    /// Outbound network via host functions.
    Net,
    /// Spawn subprocesses via host functions.
    Exec,
    /// Parameterized read-only SQL against host storage (S83-002).
    Storage,
}

/// One tool provided by a plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginToolDef {
    pub name: String,
    pub description: String,
    /// JSON Schema for the tool arguments.
    pub parameters: serde_json::Value,
}

/// A view contributed by a UI plugin (S82-008 schema v1, extended S88-001
/// views v2: nav contributions, page composition, data bindings, actions,
/// theme tokens — see docs/plugin-abi.md §3.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginViewDef {
    pub id: String,
    pub title: String,
    /// i18n keys: label overrides (locale → string), resolved by the host.
    #[serde(default)]
    pub title_i18n: std::collections::HashMap<String, String>,
    /// Route path; defaults to `/plugin/<name>/<id>` when empty.
    #[serde(default)]
    pub route: String,
    /// `declarative` (JSON panel schema) or `webview` (sandboxed webview).
    pub kind: String,
    /// Declarative: JSON file name; webview: local path or https URL.
    pub entry: String,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    /// Navigation sections this view contributes to (sidebar groups).
    #[serde(default)]
    pub nav_sections: Vec<NavSection>,
    /// Panels composing the page (declarative views).
    #[serde(default)]
    pub panels: Vec<ViewPanel>,
    /// REST data bindings fetched through the shell IPC bridge.
    #[serde(default)]
    pub bindings: Vec<ViewBinding>,
    /// Actions (buttons/forms) posting back through the shell.
    #[serde(default)]
    pub actions: Vec<ViewAction>,
    /// Theme token overrides (colors, radius) for this view.
    #[serde(default)]
    pub theme: std::collections::HashMap<String, String>,
}

/// A navigation section contribution (sidebar group).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavSection {
    pub id: String,
    pub title: String,
    /// View ids in display order.
    #[serde(default)]
    pub entries: Vec<String>,
}

/// One panel inside a declarative page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewPanel {
    /// text | table | stat | chart | list | form
    pub kind: String,
    pub title: String,
    /// Named binding (see bindings) backing this panel.
    #[serde(default)]
    pub source: String,
}

/// A REST data binding fetched by the shell on behalf of the view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewBinding {
    pub name: String,
    /// GET endpoint path (host IPC bridge, consent-scoped).
    pub endpoint: String,
}

/// An action button/form posting back through the shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewAction {
    pub id: String,
    pub label: String,
    /// POST endpoint path.
    pub endpoint: String,
}

/// The manifest.json format.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    /// Plugin ABI the module was built against (S82-001).
    #[serde(default = "default_abi_version")]
    pub abi_version: u32,
    /// Module kind; `tool` when omitted (backward compatible with S81 manifests).
    #[serde(default)]
    pub kind: PluginKind,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tools: Vec<PluginToolDef>,
    #[serde(default)]
    pub views: Vec<PluginViewDef>,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    /// SHA-256 hex of the sibling .wasm file (integrity gate). Empty for packs.
    #[serde(default)]
    pub sha256: String,
}

fn default_abi_version() -> u32 {
    HOST_ABI_VERSION
}

impl PluginManifest {
    /// Parse and validate a manifest. Tool names must be namespaced-safe
    /// (alphanumeric, dash, underscore) and unique within the plugin.
    pub fn parse(json: &str) -> anyhow::Result<Self> {
        let manifest: Self = serde_json::from_str(json)?;
        if manifest.name.is_empty() || manifest.name.len() > 64 {
            anyhow::bail!("plugin name must be 1-64 chars");
        }
        if !manifest
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            anyhow::bail!("plugin name may only contain alphanumeric, dash, underscore");
        }
        let mut seen = std::collections::HashSet::new();
        for tool in &manifest.tools {
            if !tool
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                anyhow::bail!("tool name '{}' has invalid characters", tool.name);
            }
            if !seen.insert(tool.name.clone()) {
                anyhow::bail!("duplicate tool name '{}' in manifest", tool.name);
            }
        }
        if manifest.abi_version > HOST_ABI_VERSION {
            anyhow::bail!(
                "plugin '{}' requires ABI {} but host supports {} — update the host or use an older module version",
                manifest.name,
                manifest.abi_version,
                HOST_ABI_VERSION
            );
        }
        for view in &manifest.views {
            if view.id.is_empty()
                || !view
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                anyhow::bail!("view id '{}' is invalid", view.id);
            }
            if view.kind != "declarative" && view.kind != "webview" {
                anyhow::bail!(
                    "view '{}' kind must be 'declarative' or 'webview', got '{}'",
                    view.id,
                    view.kind
                );
            }
            if view.entry.is_empty() {
                anyhow::bail!("view '{}' has empty entry", view.id);
            }
            if view.kind == "webview"
                && !view.entry.starts_with("https://")
                && view.entry.contains("://")
            {
                anyhow::bail!(
                    "webview entry must be a local path or https URL: '{}'",
                    view.entry
                );
            }
        }
        Ok(manifest)
    }

    /// Verify the manifest's sha256 against the wasm file bytes.
    pub fn verify_wasm(&self, wasm_bytes: &[u8]) -> anyhow::Result<()> {
        use sha2::Digest;
        let mut hasher = sha2::Sha256::new();
        hasher.update(wasm_bytes);
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if hex != self.sha256.to_lowercase() {
            anyhow::bail!(
                "wasm integrity mismatch for plugin '{}': manifest declares {}, file is {}",
                self.name,
                self.sha256,
                hex
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_json() -> String {
        serde_json::json!({
            "name": "echo",
            "version": "0.1.0",
            "description": "echo fixture",
            "tools": [
                {"name": "plugin_echo", "description": "echo args", "parameters": {"type": "object"}}
            ],
            "permissions": [],
            "sha256": "abc"
        })
        .to_string()
    }

    #[test]
    fn parse_valid_manifest() {
        let m = PluginManifest::parse(&manifest_json()).unwrap();
        assert_eq!(m.name, "echo");
        assert_eq!(m.tools.len(), 1);
    }

    #[test]
    fn rejects_bad_plugin_name() {
        let bad = manifest_json().replace("\"echo\"", "\"../evil\"");
        assert!(PluginManifest::parse(&bad).is_err());
    }

    #[test]
    fn rejects_duplicate_tools() {
        let dup = serde_json::json!({
            "name": "dup", "version": "1", "tools": [
                {"name": "t", "description": "a", "parameters": {}},
                {"name": "t", "description": "b", "parameters": {}}
            ],
            "permissions": [], "sha256": "x"
        })
        .to_string();
        assert!(PluginManifest::parse(&dup).is_err());
    }

    #[test]
    fn verify_wasm_detects_mismatch() {
        let mut m: PluginManifest = serde_json::from_str(&manifest_json()).unwrap();
        m.sha256 = "00".repeat(32);
        assert!(m.verify_wasm(b"wasm-bytes").is_err());
    }

    #[test]
    fn verify_wasm_accepts_match() {
        use sha2::Digest;
        let bytes = b"\0asm fixture";
        let mut hasher = sha2::Sha256::new();
        hasher.update(bytes);
        let hex: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mut m: PluginManifest = serde_json::from_str(&manifest_json()).unwrap();
        m.sha256 = hex;
        assert!(m.verify_wasm(bytes).is_ok());
    }

    #[test]
    fn defaults_abi_and_kind_for_s81_manifests() {
        // An S81-era manifest without abi_version/kind still parses.
        let m = PluginManifest::parse(&manifest_json()).unwrap();
        assert_eq!(m.abi_version, HOST_ABI_VERSION);
        assert_eq!(m.kind, PluginKind::Tool);
    }

    #[test]
    fn rejects_future_abi() {
        let future = serde_json::json!({
            "name": "future", "version": "1.0.0", "abi_version": 99,
            "sha256": "x"
        })
        .to_string();
        let err = PluginManifest::parse(&future).unwrap_err().to_string();
        assert!(err.contains("ABI 99"), "got: {err}");
    }

    #[test]
    fn accepts_valid_ui_views() {
        let with_views = serde_json::json!({
            "name": "graph-ui", "version": "1.0.0", "kind": "ui",
            "views": [
                {"id": "graph3d", "title": "Graph 3D", "kind": "declarative", "entry": "graph3d.json"},
                {"id": "explore", "title": "Explore", "kind": "webview", "entry": "https://example.com/view"}
            ],
            "sha256": ""
        })
        .to_string();
        let m = PluginManifest::parse(&with_views).unwrap();
        assert_eq!(m.views.len(), 2);
    }

    #[test]
    fn rejects_bad_view_kind_and_entry() {
        let bad_kind = serde_json::json!({
            "name": "bad", "version": "1.0.0",
            "views": [{"id": "v", "title": "V", "kind": "wasm-dom", "entry": "x.json"}],
            "sha256": ""
        })
        .to_string();
        assert!(PluginManifest::parse(&bad_kind).is_err());

        let http_view = serde_json::json!({
            "name": "bad2", "version": "1.0.0",
            "views": [{"id": "v", "title": "V", "kind": "webview", "entry": "http://example.com"}],
            "sha256": ""
        })
        .to_string();
        assert!(PluginManifest::parse(&http_view).is_err());
    }
}
