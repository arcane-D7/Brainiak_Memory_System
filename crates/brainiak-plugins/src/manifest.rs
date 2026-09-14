//! Plugin manifest format (S81-001).
//!
//! Each plugin lives as `<dir>/<name>.wasm` + `<dir>/manifest.json`.
//! The manifest declares identity, provided tools, required permissions,
//! and the SHA-256 of the wasm file (integrity gate).

use serde::{Deserialize, Serialize};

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
}

/// One tool provided by a plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginToolDef {
    pub name: String,
    pub description: String,
    /// JSON Schema for the tool arguments.
    pub parameters: serde_json::Value,
}

/// The manifest.json format.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tools: Vec<PluginToolDef>,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    /// SHA-256 hex of the sibling .wasm file (integrity gate).
    pub sha256: String,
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
}
