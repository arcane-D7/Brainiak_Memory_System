//! Provider driver modules (S82-007): gateway, models, local-models, bitnet.
//!
//! Provider adapters churn with every upstream API change. Under the frozen
//! `ModelClient` ABI, each provider ships as a **driver module**: a manifest
//! under `~/.brainiak/drivers/<provider>/manifest.json` describing models
//! and capabilities, loaded by the host. Adding a provider never rebuilds
//! the host again. Driver *code* still links during migration (provider
//! drivers keep the `ModelClient` trait linkage — separate ABI work from
//! the S83 tool cutover); the manifest + loader are the cutover surface.

use serde::{Deserialize, Serialize};

/// One model exposed by a driver.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverModel {
    pub id: String,
    #[serde(default)]
    pub context_window: u64,
    #[serde(default)]
    pub max_output: u64,
}

/// Driver manifest v1 (docs/plugin-abi.md §3.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverManifest {
    pub provider_id: String,
    pub driver_version: String,
    /// Must be <= crate::manifest::HOST_ABI_VERSION.
    pub abi_version: u32,
    #[serde(default)]
    pub models: Vec<DriverModel>,
    #[serde(default)]
    pub capabilities: DriverCapabilities,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DriverCapabilities {
    #[serde(default)]
    pub thinking: bool,
    #[serde(default)]
    pub tools: bool,
    #[serde(default)]
    pub vision: bool,
}

impl DriverManifest {
    pub fn parse(json: &str) -> anyhow::Result<Self> {
        let d: Self = serde_json::from_str(json)?;
        if d.provider_id.is_empty() {
            anyhow::bail!("driver provider_id is empty");
        }
        if d.abi_version > crate::manifest::HOST_ABI_VERSION {
            anyhow::bail!(
                "driver '{}' requires ABI {} but host supports {}",
                d.provider_id,
                d.abi_version,
                crate::manifest::HOST_ABI_VERSION
            );
        }
        Ok(d)
    }

    pub fn dir(base: &std::path::Path, provider_id: &str) -> std::path::PathBuf {
        base.join("drivers").join(provider_id)
    }
}

/// Builtin driver manifests packaged on install.
pub fn builtin_drivers() -> Vec<DriverManifest> {
    vec![
        DriverManifest {
            provider_id: "anthropic".into(),
            driver_version: env!("CARGO_PKG_VERSION").into(),
            abi_version: crate::manifest::HOST_ABI_VERSION,
            models: vec![DriverModel {
                id: "claude-default".into(),
                context_window: 200_000,
                max_output: 32_768,
            }],
            capabilities: DriverCapabilities {
                thinking: true,
                tools: true,
                vision: true,
            },
        },
        DriverManifest {
            provider_id: "openai_compatible".into(),
            driver_version: env!("CARGO_PKG_VERSION").into(),
            abi_version: crate::manifest::HOST_ABI_VERSION,
            models: vec![],
            capabilities: DriverCapabilities {
                thinking: true,
                tools: true,
                vision: false,
            },
        },
        DriverManifest {
            provider_id: "ollama".into(),
            driver_version: env!("CARGO_PKG_VERSION").into(),
            abi_version: crate::manifest::HOST_ABI_VERSION,
            models: vec![],
            capabilities: DriverCapabilities {
                thinking: false,
                tools: true,
                vision: false,
            },
        },
    ]
}

/// Write driver manifests under `~/.brainiak/drivers/`.
pub fn package_drivers(base: &std::path::Path) -> anyhow::Result<usize> {
    let mut count = 0usize;
    for driver in builtin_drivers() {
        let dir = DriverManifest::dir(base, &driver.provider_id);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec_pretty(&driver)?,
        )?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rejects_future_abi() {
        let json = serde_json::json!({
            "provider_id": "x", "driver_version": "1", "abi_version": 99
        })
        .to_string();
        assert!(DriverManifest::parse(&json).is_err());
    }

    #[test]
    fn parse_accepts_v1() {
        let json = serde_json::json!({
            "provider_id": "anthropic", "driver_version": "0.3.1", "abi_version": 1,
            "models": [{"id": "m", "context_window": 100, "max_output": 10}],
            "capabilities": {"thinking": true}
        })
        .to_string();
        let d = DriverManifest::parse(&json).unwrap();
        assert_eq!(d.models.len(), 1);
        assert!(d.capabilities.thinking);
    }

    #[test]
    fn package_writes_drivers() {
        let base = std::env::temp_dir().join(format!("brainiak-drivtest-{}", std::process::id()));
        let count = package_drivers(&base).unwrap();
        assert_eq!(count, 3);
        assert!(base.join("drivers/anthropic/manifest.json").exists());
        std::fs::remove_dir_all(base).ok();
    }
}
