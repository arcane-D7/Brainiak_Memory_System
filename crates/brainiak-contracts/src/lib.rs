//! Stable contracts shared by independently released Brainiak products.
//!
//! This crate deliberately contains no product implementation logic. It owns
//! the serialized compatibility shapes used by manifests, protocols, trust,
//! storage migrations, ANN generations, and deterministic resolution.
//!
//! The installer lifecycle (`installer` module, S102) operationalizes these
//! shapes: signed registry publication, the single activation authority,
//! migration/rollback coordination, and complete-bundle composition.

pub mod installer;

pub use installer::{
    ACTIVATION_AUTHORITY, ActivationPlan, ActivationState, COMPLETE_BUNDLE_PACKAGES,
    CompleteBundle, FailureKind, InstallerError, MigrationOutcome, MigrationPlan,
    OPTIONAL_BUNDLE_PACKAGES, OptionalCapabilityState, PublishedRegistry, RecoveryPoint,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use thiserror::Error;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const PROTOCOL_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageManifest {
    pub schema_version: u32,
    pub package: String,
    pub package_version: String,
    pub installer_version: String,
    pub bundle_version: String,
    pub protocol_version: String,
    pub abi_version: String,
    pub storage_schema_version: String,
    pub bootstrap_minimum: String,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    #[serde(default)]
    pub capabilities: BTreeSet<String>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(default)]
    pub migrations: Vec<MigrationContract>,
    pub rollback: RollbackContract,
    pub trust: TrustContract,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Artifact {
    pub platform: String,
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub signer: String,
    pub provenance_id: String,
    /// Platform triplet per artifact (S105-005): the target OS and arch the
    /// artifact was built for. Defaults to "unknown" so pre-S105 fixtures
    /// (which only carry the combined `platform` string) keep deserializing.
    #[serde(default)]
    pub target_os: String,
    #[serde(default)]
    pub target_arch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationContract {
    pub id: String,
    pub owner: String,
    pub from_schema: String,
    pub to_schema: String,
    pub backup_required: bool,
    pub forward_compatible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RollbackContract {
    pub supported: bool,
    pub minimum_retained_generations: u32,
    pub data_rollback_supported: bool,
    pub recovery_document: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustContract {
    pub publisher: String,
    pub trust_root: String,
    pub key_id: String,
    pub signature: String,
    pub issued_at: String,
    pub expires_at: String,
    pub revocation_epoch: u64,
    pub manifest_nonce: String,
    pub authorization: PackageAuthorization,
    pub provenance: ProvenanceBinding,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageAuthorization {
    pub allowed_capabilities: BTreeSet<String>,
    pub user_consent_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProvenanceBinding {
    pub builder_id: String,
    pub source_revision: String,
    pub workflow_id: String,
    pub signer_id: String,
}

impl PackageManifest {
    pub fn validate(&self) -> Result<(), ContractError> {
        if self.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(ContractError::UnsupportedSchema(self.schema_version));
        }
        if self.package.trim().is_empty() || self.package_version.trim().is_empty() {
            return Err(ContractError::Invalid(
                "package identity is required".into(),
            ));
        }
        if self.installer_version.trim().is_empty()
            || self.bundle_version.trim().is_empty()
            || self.protocol_version.trim().is_empty()
            || self.abi_version.trim().is_empty()
            || self.storage_schema_version.trim().is_empty()
            || self.bootstrap_minimum.trim().is_empty()
        {
            return Err(ContractError::Invalid(
                "all compatibility versions are required".into(),
            ));
        }
        if self.rollback.recovery_document.trim().is_empty() {
            return Err(ContractError::Invalid(
                "rollback recovery document is required".into(),
            ));
        }
        if self.trust.publisher.trim().is_empty()
            || self.trust.trust_root.trim().is_empty()
            || self.trust.key_id.trim().is_empty()
            || self.trust.signature.trim().is_empty()
            || self.trust.manifest_nonce.trim().is_empty()
        {
            return Err(ContractError::Invalid(
                "trust identity and replay fields are required".into(),
            ));
        }
        if self.trust.provenance.builder_id.trim().is_empty()
            || self.trust.provenance.source_revision.trim().is_empty()
            || self.trust.provenance.workflow_id.trim().is_empty()
            || self.trust.provenance.signer_id.trim().is_empty()
        {
            return Err(ContractError::Invalid(
                "provenance binding is incomplete".into(),
            ));
        }
        for artifact in &self.artifacts {
            if artifact.sha256.len() != 64
                || !artifact.sha256.chars().all(|c| c.is_ascii_hexdigit())
            {
                return Err(ContractError::Invalid(format!(
                    "invalid SHA-256 for {}",
                    artifact.platform
                )));
            }
            if artifact.signer.trim().is_empty() || artifact.provenance_id.trim().is_empty() {
                return Err(ContractError::Invalid(
                    "artifact signer and provenance are required".into(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ContractError {
    #[error("unsupported schema version {0}")]
    UnsupportedSchema(u32),
    #[error("invalid contract: {0}")]
    Invalid(String),
    #[error("package conflict: {0}")]
    Conflict(String),
    #[error("package not found: {0}")]
    PackageNotFound(String),
    #[error("unsupported protocol version {0}")]
    UnsupportedProtocol(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProtocolEnvelope<T> {
    pub schema_version: u32,
    pub protocol: String,
    pub protocol_version: String,
    pub message_id: String,
    pub correlation_id: String,
    pub sequence: u64,
    pub idempotency_key: String,
    pub event_kind: String,
    pub capabilities: BTreeSet<String>,
    pub payload: T,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProtocolError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub terminal: bool,
}

pub fn negotiate_protocol(
    local_version: &str,
    remote_version: &str,
    required_capabilities: &BTreeSet<String>,
    offered_capabilities: &BTreeSet<String>,
) -> Result<BTreeSet<String>, ContractError> {
    if local_version != remote_version {
        return Err(ContractError::UnsupportedProtocol(format!(
            "local {local_version}, remote {remote_version}"
        )));
    }
    let missing: Vec<_> = required_capabilities
        .difference(offered_capabilities)
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(ContractError::Conflict(format!(
            "missing capabilities: {}",
            missing.join(", ")
        )));
    }
    Ok(required_capabilities
        .intersection(offered_capabilities)
        .cloned()
        .collect())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnnIdentity {
    pub model_id: String,
    pub model_checksum: String,
    pub dimension: usize,
    pub normalization: String,
    pub metric: String,
    pub generation: u64,
    pub index_format: String,
}

impl AnnIdentity {
    pub fn validate_compatible(&self, other: &Self) -> Result<(), ContractError> {
        if self.model_id != other.model_id
            || self.model_checksum != other.model_checksum
            || self.dimension != other.dimension
            || self.normalization != other.normalization
            || self.metric != other.metric
            || self.index_format != other.index_format
        {
            return Err(ContractError::Conflict(
                "ANN vector-space identity mismatch".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistryFixture {
    pub packages: Vec<PackageManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolutionRequest {
    pub required_packages: Vec<String>,
    pub platform: String,
    /// Host platform triplet (S105-005). Empty when the caller only has the
    /// combined `platform` string (legacy requests); the resolver then falls
    /// back to exact `platform` match. When set, artifact selection is strict
    /// on both `target_os` and `target_arch` and never falls across platforms.
    #[serde(default)]
    pub target_os: String,
    #[serde(default)]
    pub target_arch: String,
    pub bundle_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolutionLock {
    pub schema_version: u32,
    pub platform: String,
    pub bundle_version: String,
    pub packages: BTreeMap<String, LockedPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LockedPackage {
    pub version: String,
    pub artifact_sha256: String,
    pub signer: String,
}

/// Whether an artifact targets the host described by `request`.
///
/// S105-005: when the request carries a platform triplet (`target_os` +
/// `target_arch`), only an artifact whose triplet matches exactly qualifies —
/// there is no cross-platform fallback. Legacy requests (triplet empty) keep
/// matching on the combined `platform` string.
fn artifact_matches_host(request: &ResolutionRequest, artifact: &Artifact) -> bool {
    let triplet = !request.target_os.is_empty() && !request.target_arch.is_empty();
    if triplet {
        artifact.target_os == request.target_os && artifact.target_arch == request.target_arch
    } else {
        artifact.platform == request.platform
    }
}

pub fn resolve_registry(
    fixture: &RegistryFixture,
    request: &ResolutionRequest,
) -> Result<ResolutionLock, ContractError> {
    let mut by_name: HashMap<&str, Vec<&PackageManifest>> = HashMap::new();
    for package in &fixture.packages {
        package.validate()?;
        by_name
            .entry(package.package.as_str())
            .or_default()
            .push(package);
    }

    let mut selected = BTreeMap::new();
    let mut pending = request.required_packages.clone();
    pending.sort();
    while let Some(name) = pending.pop() {
        if selected.contains_key(&name) {
            continue;
        }
        let candidates = by_name
            .get(name.as_str())
            .ok_or_else(|| ContractError::PackageNotFound(name.clone()))?;
        let candidate = candidates
            .iter()
            .filter(|manifest| manifest.bundle_version == request.bundle_version)
            .filter(|manifest| {
                manifest
                    .artifacts
                    .iter()
                    .any(|a| artifact_matches_host(request, a))
            })
            .max_by(|left, right| left.package_version.cmp(&right.package_version))
            .ok_or_else(|| {
                ContractError::Conflict(format!("no compatible {name} for {}", request.platform))
            })?;

        for (dependency, requirement) in &candidate.dependencies {
            let dep = by_name
                .get(dependency.as_str())
                .ok_or_else(|| ContractError::PackageNotFound(dependency.clone()))?;
            if !dep
                .iter()
                .any(|manifest| version_matches(&manifest.package_version, requirement))
            {
                return Err(ContractError::Conflict(format!(
                    "{name} requires {dependency} {requirement}"
                )));
            }
            pending.push(dependency.clone());
        }

        let artifact = candidate
            .artifacts
            .iter()
            .find(|artifact| artifact_matches_host(request, artifact))
            .ok_or_else(|| ContractError::Conflict(format!("missing artifact for {name}")))?;
        selected.insert(
            name,
            LockedPackage {
                version: candidate.package_version.clone(),
                artifact_sha256: artifact.sha256.clone(),
                signer: artifact.signer.clone(),
            },
        );
    }

    Ok(ResolutionLock {
        schema_version: MANIFEST_SCHEMA_VERSION,
        platform: request.platform.clone(),
        bundle_version: request.bundle_version.clone(),
        packages: selected,
    })
}

fn version_matches(version: &str, requirement: &str) -> bool {
    version_matches_public(version, requirement)
}

/// Public semver-requirement check shared with the installer lifecycle
/// (S102-003 single-product rollback guard): `*`, exact, or `^major`.
pub fn version_matches_public(version: &str, requirement: &str) -> bool {
    requirement == "*"
        || requirement == version
        || requirement
            .strip_prefix('^')
            .and_then(|major| version.split('.').next().map(|v| v == major))
            .unwrap_or(false)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trust() -> TrustContract {
        TrustContract {
            publisher: "brainiak-dev".into(),
            trust_root: "root-2026".into(),
            key_id: "key-1".into(),
            signature: "sig".into(),
            issued_at: "2026-09-27T00:00:00Z".into(),
            expires_at: "2027-09-27T00:00:00Z".into(),
            revocation_epoch: 1,
            manifest_nonce: "nonce-1".into(),
            authorization: PackageAuthorization {
                allowed_capabilities: BTreeSet::new(),
                user_consent_required: true,
            },
            provenance: ProvenanceBinding {
                builder_id: "builder-1".into(),
                source_revision: "abc".into(),
                workflow_id: "workflow-1".into(),
                signer_id: "key-1".into(),
            },
        }
    }

    fn package(name: &str, version: &str) -> PackageManifest {
        PackageManifest {
            schema_version: 1,
            package: name.into(),
            package_version: version.into(),
            installer_version: "1".into(),
            bundle_version: "1".into(),
            protocol_version: "1".into(),
            abi_version: "1".into(),
            storage_schema_version: "1".into(),
            bootstrap_minimum: "1".into(),
            dependencies: BTreeMap::new(),
            capabilities: BTreeSet::new(),
            artifacts: vec![Artifact {
                platform: "windows-x86_64".into(),
                target_os: "windows".into(),
                target_arch: "x86_64".into(),
                url: format!("https://registry.invalid/{name}-{version}"),
                sha256: "a".repeat(64),
                size_bytes: 1,
                signer: "key-1".into(),
                provenance_id: "prov-1".into(),
            }],
            migrations: Vec::new(),
            rollback: RollbackContract {
                supported: true,
                minimum_retained_generations: 2,
                data_rollback_supported: false,
                recovery_document: "docs/recovery.md".into(),
            },
            trust: trust(),
        }
    }

    #[test]
    fn rejects_invalid_schema_and_trust() {
        let mut manifest = package("memory", "1.0.0");
        manifest.schema_version = 99;
        assert_eq!(
            manifest.validate(),
            Err(ContractError::UnsupportedSchema(99))
        );
        manifest.schema_version = 1;
        manifest.trust.key_id.clear();
        assert!(matches!(
            manifest.validate(),
            Err(ContractError::Invalid(_))
        ));
    }

    #[test]
    fn negotiates_capabilities_and_rejects_missing_values() {
        let required = BTreeSet::from(["cancel".into(), "replay-safe".into()]);
        let offered = BTreeSet::from(["cancel".into(), "replay-safe".into(), "retry".into()]);
        assert_eq!(
            negotiate_protocol("1", "1", &required, &offered).unwrap(),
            required
        );
        assert!(negotiate_protocol("1", "2", &required, &offered).is_err());
        assert!(negotiate_protocol("1", "1", &required, &BTreeSet::new()).is_err());
    }

    #[test]
    fn rejects_ann_identity_mismatch() {
        let first = AnnIdentity {
            model_id: "embed-v1".into(),
            model_checksum: "abc".into(),
            dimension: 384,
            normalization: "l2".into(),
            metric: "cosine".into(),
            generation: 1,
            index_format: "hnsw-v1".into(),
        };
        let mut second = first.clone();
        second.dimension = 768;
        assert!(first.validate_compatible(&second).is_err());
    }

    #[test]
    fn resolves_complete_bundle_deterministically() {
        let mut core = package("core", "1.0.0");
        core.dependencies.insert("memory".into(), "^1".into());
        let registry = RegistryFixture {
            packages: vec![core, package("memory", "1.2.0"), package("memory", "1.1.0")],
        };
        let request = ResolutionRequest {
            required_packages: vec!["core".into()],
            platform: "windows-x86_64".into(),
            target_os: "windows".into(),
            target_arch: "x86_64".into(),
            bundle_version: "1".into(),
        };
        let lock = resolve_registry(&registry, &request).unwrap();
        assert_eq!(lock.packages["memory"].version, "1.2.0");
        assert_eq!(lock.packages.len(), 2);
        assert!(
            resolve_registry(
                &registry,
                &ResolutionRequest {
                    required_packages: vec!["missing".into()],
                    ..request
                }
            )
            .is_err()
        );
    }

    #[test]
    fn hashes_artifacts_stably() {
        assert_eq!(
            sha256_hex(b"brainiak"),
            "73b560f33e99cc9587f5cc7b2294d42989c74a6d4fea49db7bed5fa6e1e6a2e2"
        );
    }

    #[test]
    fn validates_shared_manifest_fixtures() {
        let valid: PackageManifest =
            serde_json::from_str(include_str!("../fixtures/package-manifest.valid.json")).unwrap();
        assert!(valid.validate().is_ok());

        let invalid: PackageManifest =
            serde_json::from_str(include_str!("../fixtures/package-manifest.invalid.json"))
                .unwrap();
        assert!(matches!(
            invalid.validate(),
            Err(ContractError::UnsupportedSchema(99))
        ));
    }

    #[test]
    fn parses_shared_protocol_fixture() {
        let envelope: ProtocolEnvelope<serde_json::Value> =
            serde_json::from_str(include_str!("../fixtures/protocol-envelope.json")).unwrap();
        assert_eq!(envelope.protocol, "brainiak-events");
        assert_eq!(envelope.sequence, 7);
        assert!(envelope.capabilities.contains("replay-safe"));
    }

    // ── S105-005: per-platform triplet, strict host-OS selection ────────────

    /// Package whose artifact targets a specific OS/arch triplet.
    fn package_for(
        name: &str,
        version: &str,
        platform: &str,
        os: &str,
        arch: &str,
    ) -> PackageManifest {
        let mut m = package(name, version);
        m.artifacts = vec![Artifact {
            platform: platform.into(),
            target_os: os.into(),
            target_arch: arch.into(),
            url: format!("https://registry.invalid/{name}-{version}-{os}-{arch}"),
            sha256: sha256_hex(format!("{name}:{version}:{os}:{arch}").as_bytes()),
            size_bytes: 1,
            signer: "key-1".into(),
            provenance_id: "prov-1".into(),
        }];
        m
    }

    #[test]
    fn triplet_selects_correct_artifact_per_os() {
        // Same package published for two OSes with different artifact digests.
        let registry = RegistryFixture {
            packages: vec![
                package_for("mem", "1.0.0", "windows-x86_64", "windows", "x86_64"),
                package_for("mem", "1.0.0", "linux-x86_64", "linux", "x86_64"),
            ],
        };
        let win = resolve_registry(
            &registry,
            &ResolutionRequest {
                required_packages: vec!["mem".into()],
                platform: "windows-x86_64".into(),
                target_os: "windows".into(),
                target_arch: "x86_64".into(),
                bundle_version: "1".into(),
            },
        )
        .unwrap();
        assert_eq!(win.platform, "windows-x86_64");
        assert_eq!(win.packages["mem"].version, "1.0.0");

        let linux = resolve_registry(
            &registry,
            &ResolutionRequest {
                required_packages: vec!["mem".into()],
                platform: "linux-x86_64".into(),
                target_os: "linux".into(),
                target_arch: "x86_64".into(),
                bundle_version: "1".into(),
            },
        )
        .unwrap();
        assert_eq!(linux.platform, "linux-x86_64");
        // Different artifacts → different locked digests, proving no
        // cross-OS fallback.
        assert_ne!(
            win.packages["mem"].artifact_sha256,
            linux.packages["mem"].artifact_sha256
        );
    }

    #[test]
    fn triplet_rejects_missing_platform_instead_of_falling_back() {
        // Only windows artifact exists; a linux host must error closed.
        let registry = RegistryFixture {
            packages: vec![package_for(
                "mem",
                "1.0.0",
                "windows-x86_64",
                "windows",
                "x86_64",
            )],
        };
        let err = resolve_registry(
            &registry,
            &ResolutionRequest {
                required_packages: vec!["mem".into()],
                platform: "linux-x86_64".into(),
                target_os: "linux".into(),
                target_arch: "x86_64".into(),
                bundle_version: "1".into(),
            },
        )
        .unwrap_err();
        assert!(
            matches!(err, ContractError::Conflict(_)),
            "expected closed error, got {err:?}"
        );
    }

    #[test]
    fn triplet_assembles_mixed_platform_bundle() {
        // core is linux-only, memory is windows-only; a linux request must
        // reject the missing memory artifact rather than silently using a
        // cross-platform one.
        let mut core = package_for("core", "1.0.0", "linux-x86_64", "linux", "x86_64");
        core.dependencies.insert("memory".into(), "^1".into());
        let registry = RegistryFixture {
            packages: vec![
                core,
                package_for("memory", "1.0.0", "windows-x86_64", "windows", "x86_64"),
            ],
        };
        let err = resolve_registry(
            &registry,
            &ResolutionRequest {
                required_packages: vec!["core".into()],
                platform: "linux-x86_64".into(),
                target_os: "linux".into(),
                target_arch: "x86_64".into(),
                bundle_version: "1".into(),
            },
        )
        .unwrap_err();
        assert!(
            matches!(err, ContractError::Conflict(_)),
            "expected closed error for mixed-platform bundle, got {err:?}"
        );
    }
}
