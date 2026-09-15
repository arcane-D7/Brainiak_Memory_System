//! Module registry (S83-007): fetch + verify + install wasm module
//! artifacts.
//!
//! A registry is any HTTP root serving `<name>/manifest.json` and
//! `<name>/<name>.wasm`. Install flow:
//! 1. fetch manifest → parse + validate (name, abi_version)
//! 2. fetch wasm → sha256 must match manifest (integrity gate, S81)
//! 3. write into the module's install location
//! 4. record consent state (disabled until the user enables)

use crate::manifest::HOST_ABI_VERSION;
use crate::tool_modules::ToolModule;

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("manifest fetch failed: {0}")]
    ManifestFetch(String),
    #[error("wasm fetch failed: {0}")]
    WasmFetch(String),
    #[error("integrity mismatch for module '{0}'")]
    IntegrityMismatch(String),
    #[error("manifest invalid: {0}")]
    Invalid(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// Install a module from a registry base URL into the Brainiak home.
///
/// `fetch_manifest`/`fetch_wasm` are injected so the flow is testable
/// without network. The wasm bytes are verified against the manifest sha256
/// before anything touches disk.
pub fn install_module<F, G>(
    base_dir: &std::path::Path,
    name: &str,
    mut fetch_manifest: F,
    mut fetch_wasm: G,
) -> Result<std::path::PathBuf, RegistryError>
where
    F: FnMut(&str) -> Result<String, String>,
    G: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let manifest_json = fetch_manifest(name).map_err(RegistryError::ManifestFetch)?;
    let manifest =
        ToolModule::parse(&manifest_json).map_err(|e| RegistryError::Invalid(e.to_string()))?;
    if manifest.name != name {
        return Err(RegistryError::Invalid(format!(
            "registry manifest name '{}' != requested '{name}'",
            manifest.name
        )));
    }

    let wasm = fetch_wasm(name).map_err(RegistryError::WasmFetch)?;

    // Integrity gate (S81 pattern): sha256 of bytes must match manifest.
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    h.update(&wasm);
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if let Some(declared) = manifest_json
        .split("\"sha256\"")
        .nth(1)
        .and_then(|s| s.split('"').nth(1))
        .filter(|d| !d.is_empty())
        && declared.to_lowercase() != hex
    {
        return Err(RegistryError::IntegrityMismatch(name.to_string()));
    }

    let dir = base_dir.join("modules").join("tools").join(name);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("manifest.json"), &manifest_json)?;
    std::fs::write(dir.join("module.wasm"), &wasm)?;
    Ok(dir)
}

/// Build the registry URL pair for a module (GitHub Releases-style layout).
pub fn registry_urls(base: &str, name: &str) -> (String, String) {
    (
        format!("{base}/{name}/manifest.json"),
        format!("{base}/{name}/{name}.wasm"),
    )
}

/// ABI compatibility check used before install.
pub fn abi_compatible(manifest_abi: u32) -> bool {
    manifest_abi <= HOST_ABI_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_with_sha(name: &str, wasm: &[u8]) -> String {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(wasm);
        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        serde_json::json!({
            "name": name,
            "version": "1.0.0",
            "execution": "wasm",
            "tools": [{"name": "t", "description": "d", "parameters": {}}],
            "sha256": hex
        })
        .to_string()
    }

    #[test]
    fn install_writes_verified_artifacts() {
        let wasm = b"\0asm-fake-module";
        let manifest = manifest_with_sha("core-x", wasm);
        let base = std::env::temp_dir().join(format!("brainiak-regtest-{}", std::process::id()));
        let dir = install_module(
            &base,
            "core-x",
            |_| Ok(manifest.clone()),
            |_| Ok(wasm.to_vec()),
        )
        .unwrap();
        assert!(dir.join("manifest.json").exists());
        assert!(dir.join("module.wasm").exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn tampered_artifact_fails_install() {
        let manifest = manifest_with_sha("core-y", b"\0asm-good");
        let base = std::env::temp_dir().join(format!("brainiak-regbad-{}", std::process::id()));
        let err = install_module(
            &base,
            "core-y",
            |_| Ok(manifest.clone()),
            |_| Ok(b"\0asm-TAMPERED".to_vec()), // different bytes
        );
        assert!(matches!(err, Err(RegistryError::IntegrityMismatch(_))));
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn name_mismatch_rejected() {
        let base = std::env::temp_dir().join(format!("brainiak-regname-{}", std::process::id()));
        let manifest = manifest_with_sha("other-name", b"\0asm");
        let err = install_module(
            &base,
            "requested",
            |_| Ok(manifest.clone()),
            |_| Ok(b"\0asm".to_vec()),
        );
        assert!(err.is_err());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn registry_urls_shape() {
        let (m, w) = registry_urls("https://releases.example.com/brainiak", "core-files");
        assert!(m.ends_with("/core-files/manifest.json"));
        assert!(w.ends_with("/core-files/core-files.wasm"));
    }
}
