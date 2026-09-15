//! Plugin discovery (S81-001).
//!
//! Read-only scan of `~/.brainiak/plugins/` (overridable): each subdirectory
//! or `<name>.wasm` + `manifest.json` pair becomes a `DiscoveredPlugin`.
//! Malformed manifests are skipped with an error record — the host continues.

use crate::manifest::PluginManifest;
use std::path::{Path, PathBuf};

/// Default plugins directory.
pub fn default_plugins_dir() -> PathBuf {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".brainiak")
        .join("plugins")
}

/// Overridable plugins dir (brainiak.json → plugins.dir).
#[derive(Debug, Clone)]
pub struct PluginsDir(pub PathBuf);

impl Default for PluginsDir {
    fn default() -> Self {
        Self(default_plugins_dir())
    }
}

/// One discovered plugin (manifest parsed, wasm NOT yet loaded).
#[derive(Debug, Clone)]
pub struct DiscoveredPlugin {
    pub manifest: PluginManifest,
    pub wasm_path: PathBuf,
}

/// A discovery problem (logged, never fatal).
#[derive(Debug, Clone)]
pub struct DiscoveryError {
    pub path: PathBuf,
    pub message: String,
}

/// Scan the plugins dir. Returns (plugins, errors) — deterministic order
/// (sorted by name) for stable manifests.
pub fn discover_plugins(dir: &Path) -> (Vec<DiscoveredPlugin>, Vec<DiscoveryError>) {
    let mut plugins = Vec::new();
    let mut errors = Vec::new();

    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return (plugins, errors), // missing dir = no plugins
    };

    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new(); // (wasm, manifest)
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // <dir>/<name>/ with manifest.json + <name>.wasm
            let manifest = path.join("manifest.json");
            let wasm = path.join(format!(
                "{}.wasm",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("")
            ));
            if manifest.exists() {
                candidates.push((wasm, manifest));
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("wasm") {
            // <dir>/<name>.wasm + <dir>/<name>.manifest.json
            let manifest = path.with_extension("manifest.json");
            if manifest.exists() {
                candidates.push((path, manifest));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0));

    for (wasm_path, manifest_path) in candidates {
        match std::fs::read_to_string(&manifest_path) {
            Ok(json) => match PluginManifest::parse(&json) {
                Ok(manifest) => match std::fs::read(&wasm_path) {
                    Ok(bytes) => match manifest.verify_wasm(&bytes) {
                        Ok(()) => plugins.push(DiscoveredPlugin {
                            manifest,
                            wasm_path,
                        }),
                        Err(e) => errors.push(DiscoveryError {
                            path: manifest_path,
                            message: e.to_string(),
                        }),
                    },
                    Err(e) => errors.push(DiscoveryError {
                        path: wasm_path,
                        message: format!("cannot read wasm: {e}"),
                    }),
                },
                Err(e) => errors.push(DiscoveryError {
                    path: manifest_path,
                    message: format!("invalid manifest: {e}"),
                }),
            },
            Err(e) => errors.push(DiscoveryError {
                path: manifest_path,
                message: format!("cannot read manifest: {e}"),
            }),
        }
    }

    plugins.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
    (plugins, errors)
}

/// Ensure the plugins dir exists (created on harness init).
pub fn ensure_plugins_dir(dir: &Path) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    Ok(dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Unique per call: nanos alone collide when parallel tests start within
    /// the same coarse timestamp slice on Windows.
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn tmp() -> PathBuf {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!(
            "brainiak-plugins-{}-{seq}",
            uuid_simple()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn uuid_simple() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            .to_string()
    }

    fn write_plugin(dir: &Path, name: &str, wasm: &[u8]) {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(wasm);
        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let manifest = serde_json::json!({
            "name": name, "version": "0.1.0",
            "tools": [{"name": format!("{name}_tool"), "description": "t", "parameters": {}}],
            "permissions": [], "sha256": hex,
        });
        std::fs::write(dir.join(format!("{name}.wasm")), wasm).unwrap();
        std::fs::write(
            dir.join(format!("{name}.manifest.json")),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn missing_dir_yields_empty() {
        let (plugins, errors) =
            discover_plugins(&PathBuf::from("/nonexistent-brainiak-plugins-xyz"));
        assert!(plugins.is_empty() && errors.is_empty());
    }

    #[test]
    fn discovers_valid_plugin() {
        let dir = tmp();
        write_plugin(&dir, "echo", b"\0asm-echo");
        let (plugins, errors) = discover_plugins(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].manifest.name, "echo");
    }

    #[test]
    fn integrity_mismatch_skipped_with_error() {
        let dir = tmp();
        write_plugin(&dir, "bad", b"\0asm-bad");
        // Corrupt the wasm after the manifest was written.
        std::fs::write(dir.join("bad.wasm"), b"corrupted").unwrap();
        let (plugins, errors) = discover_plugins(&dir);
        assert!(plugins.is_empty());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("integrity mismatch"));
    }

    #[test]
    fn malformed_manifest_skipped() {
        let dir = tmp();
        std::fs::write(dir.join("x.wasm"), b"\0asm").unwrap();
        std::fs::write(dir.join("x.manifest.json"), "{not json").unwrap();
        let (plugins, errors) = discover_plugins(&dir);
        assert!(plugins.is_empty());
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn deterministic_order() {
        let dir = tmp();
        write_plugin(&dir, "zeta", b"\0asm-z");
        write_plugin(&dir, "alpha", b"\0asm-a");
        let (plugins, _) = discover_plugins(&dir);
        assert_eq!(plugins[0].manifest.name, "alpha");
        assert_eq!(plugins[1].manifest.name, "zeta");
    }
}
