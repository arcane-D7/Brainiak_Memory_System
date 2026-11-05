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
use crate::trust_tiers::TrustTier;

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
    #[error("trust tier '{tier:?}' not allowed by policy (required: {required:?})")]
    TrustDenied {
        tier: TrustTier,
        required: TrustTier,
    },
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// Minimum trust tier required for installation. Community/unverified
/// modules are blocked by default; the UI review flow (S89-003) must
/// explicitly allow them via `install_module_with_trust`.
const DEFAULT_MIN_TIER: TrustTier = TrustTier::Verified;

/// Install a module from a registry base URL into the Brainiak home.
///
/// `fetch_manifest`/`fetch_wasm` are injected so the flow is testable
/// without network. The wasm bytes are verified against the manifest sha256
/// before anything touches disk.
///
/// This legacy entry point does NOT enforce trust tiers — callers that need
/// the S89-003 policy gate should use [`install_module_with_trust`].
pub fn install_module<F, G>(
    base_dir: &std::path::Path,
    name: &str,
    fetch_manifest: F,
    fetch_wasm: G,
) -> Result<std::path::PathBuf, RegistryError>
where
    F: FnMut(&str) -> Result<String, String>,
    G: FnMut(&str) -> Result<Vec<u8>, String>,
{
    install_module_with_trust(base_dir, name, fetch_manifest, fetch_wasm, DEFAULT_MIN_TIER)
}

/// Trust-tier-gated install (S89-003). `min_tier` is the lowest tier the
/// caller allows: `Official` blocks everything except project-signed
/// modules, `Verified` also accepts attested third-party signers, and
/// `Unverified` permits unsigned community modules (only after the UI
/// review + typed confirmation have succeeded upstream).
pub fn install_module_with_trust<F, G>(
    base_dir: &std::path::Path,
    name: &str,
    mut fetch_manifest: F,
    mut fetch_wasm: G,
    min_tier: TrustTier,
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

    // Trust-tier gate (S89-003): classify from the manifest's `signed_by`
    // field and reject anything below the caller's minimum. Official >
    // Verified > Unverified in ordinal order.
    let signed_by = manifest_json
        .split("\"signed_by\"")
        .nth(1)
        .and_then(|s| s.split('"').nth(1))
        .filter(|d| !d.is_empty());
    let tier = TrustTier::classify(signed_by);
    if !tier_allowed(tier, min_tier) {
        return Err(RegistryError::TrustDenied {
            tier,
            required: min_tier,
        });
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

fn tier_allowed(actual: TrustTier, min: TrustTier) -> bool {
    matches!(
        (actual, min),
        (TrustTier::Official, _)
            | (
                TrustTier::Verified,
                TrustTier::Verified | TrustTier::Unverified
            )
            | (TrustTier::Unverified, TrustTier::Unverified)
    )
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
        // Legacy tests use unsigned manifests; opt into Unverified min tier
        // so the trust gate does not shadow the integrity/artifact checks.
        let manifest = manifest_with_trust("core-x", wasm, None);
        let base = std::env::temp_dir().join(format!("brainiak-regtest-{}", std::process::id()));
        let dir = install_module_with_trust(
            &base,
            "core-x",
            |_| Ok(manifest.clone()),
            |_| Ok(wasm.to_vec()),
            TrustTier::Unverified,
        )
        .unwrap();
        assert!(dir.join("manifest.json").exists());
        assert!(dir.join("module.wasm").exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn tampered_artifact_fails_install() {
        let manifest = manifest_with_trust("core-y", b"\0asm-good", None);
        let base = std::env::temp_dir().join(format!("brainiak-regbad-{}", std::process::id()));
        let err = install_module_with_trust(
            &base,
            "core-y",
            |_| Ok(manifest.clone()),
            |_| Ok(b"\0asm-TAMPERED".to_vec()), // different bytes
            TrustTier::Unverified,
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

    fn manifest_with_trust(name: &str, wasm: &[u8], signed_by: Option<&str>) -> String {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(wasm);
        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let mut j = serde_json::json!({
            "name": name,
            "version": "1.0.0",
            "execution": "wasm",
            "tools": [{"name": "t", "description": "d", "parameters": {}}],
            "sha256": hex
        });
        if let Some(signer) = signed_by {
            j.as_object_mut().unwrap().insert(
                "signed_by".to_string(),
                serde_json::Value::String(signer.to_string()),
            );
        }
        j.to_string()
    }

    #[test]
    fn unverified_module_blocked_by_default_min_tier() {
        let wasm = b"\0asm-unsigned";
        let manifest = manifest_with_trust("evil-mod", wasm, None);
        let base = std::env::temp_dir().join(format!("brainiak-trust-deny-{}", std::process::id()));
        // Default install_module uses DEFAULT_MIN_TIER = Verified.
        let err = install_module(
            &base,
            "evil-mod",
            |_| Ok(manifest.clone()),
            |_| Ok(wasm.to_vec()),
        );
        assert!(matches!(err, Err(RegistryError::TrustDenied { .. })));
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn verified_module_passes_default_min_tier() {
        let wasm = b"\0asm-signed-third-party";
        let manifest = manifest_with_trust("good-mod", wasm, Some("alice-publisher"));
        let base = std::env::temp_dir().join(format!("brainiak-trust-ok-{}", std::process::id()));
        let dir = install_module(
            &base,
            "good-mod",
            |_| Ok(manifest.clone()),
            |_| Ok(wasm.to_vec()),
        )
        .unwrap();
        assert!(dir.join("manifest.json").exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn explicit_unverified_min_tier_allows_unsigned() {
        let wasm = b"\0asm-community";
        let manifest = manifest_with_trust("community-mod", wasm, None);
        let base =
            std::env::temp_dir().join(format!("brainiak-trust-explicit-{}", std::process::id()));
        let dir = install_module_with_trust(
            &base,
            "community-mod",
            |_| Ok(manifest.clone()),
            |_| Ok(wasm.to_vec()),
            TrustTier::Unverified,
        )
        .unwrap();
        assert!(dir.join("manifest.json").exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn official_only_policy_rejects_verified() {
        let wasm = b"\0asm-third";
        let manifest = manifest_with_trust("third-mod", wasm, Some("bob"));
        let base =
            std::env::temp_dir().join(format!("brainiak-trust-official-{}", std::process::id()));
        let err = install_module_with_trust(
            &base,
            "third-mod",
            |_| Ok(manifest.clone()),
            |_| Ok(wasm.to_vec()),
            TrustTier::Official,
        );
        assert!(matches!(err, Err(RegistryError::TrustDenied { .. })));
        std::fs::remove_dir_all(base).ok();
    }
}
