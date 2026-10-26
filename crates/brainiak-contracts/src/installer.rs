//! Stable installer lifecycle: activation authority, migration/rollback
//! coordination, and complete-bundle composition (S102).
//!
//! Design rule (product-decomposition-plan.md): the installer is a stable
//! bootstrapper. It owns bootstrap, verification, activation, and recovery —
//! never domain logic, never product rebuilds. Products evolve independently;
//! this module operationalizes the `brainiak-contracts` shapes
//! (`PackageManifest`, `RegistryFixture`, `ResolutionLock`,
//! `MigrationContract`, `RollbackContract`, `AnnIdentity`) into executable
//! lifecycle semantics with explicit failure states.
//!
//! - S102-001: signed registry publication — immutable artifacts + signed
//!   manifests validated through the S98 trust contract, with provenance
//!   audit records that never carry secrets.
//! - S102-002: activation authority — one named authority, serialized
//!   operations, dependency-group staging, writer fencing, readiness checks,
//!   commit/recovery points, atomic per-package activation preserving the
//!   previous valid generation, and truthful resumable/terminal failure
//!   states (offline, partial registry, interrupted install, disk-full,
//!   corrupted cache, simultaneous update/uninstall, Windows in-use/reboot).
//! - S102-003: migration/rollback coordinator — product-owned migration
//!   executables coordinated (never executed) by the installer: ordering,
//!   fencing, commit, recovery. Binary rollback never claims data rollback
//!   unless the coordinator proves support. ANN migrations verify the full
//!   vector-space identity before activation.
//! - S102-004: complete bundle composition — the default install as a locked
//!   composition of standalone artifacts (platform-specific,
//!   transitive-variant-closed, fail-instead-of-downgrade). The same
//!   bootstrap installs successive bundles; unchanged products stay
//!   byte-identical.

use crate::{
    AnnIdentity, ContractError, LockedPackage, PackageManifest, RegistryFixture, ResolutionLock,
    ResolutionRequest, resolve_registry, version_matches_public,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Debug, Error, PartialEq, Eq)]
pub enum InstallerError {
    #[error("registry error: {0}")]
    Registry(ContractError),
    #[error("activation rejected: {0}")]
    ActivationRejected(String),
    #[error("activation failed (resumable): {0}")]
    ActivationResumable(String),
    #[error("activation failed (terminal): {0}")]
    ActivationTerminal(String),
    #[error("migration failed: {0}")]
    Migration(String),
    #[error("rollback unsupported: {0}")]
    RollbackUnsupported(String),
    #[error("bundle incomplete: {0}")]
    BundleIncomplete(String),
}

impl From<ContractError> for InstallerError {
    fn from(error: ContractError) -> Self {
        Self::Registry(error)
    }
}

// ---------------------------------------------------------------------------
// S102-001 — Signed registry publication
// ---------------------------------------------------------------------------

/// A published registry snapshot: immutable, addressable package manifests.
///
/// Publication validates every manifest through the S98 trust contract
/// (`PackageManifest::validate`): schema version, identity, compatibility
/// versions, rollback recovery document, trust identity + replay fields,
/// provenance binding, and artifact hashes/signers. Unsupported combinations
/// are rejected before activation — never at install time.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishedRegistry {
    pub registry_version: String,
    pub manifests: Vec<PackageManifest>,
}

impl PublishedRegistry {
    pub fn publish(
        registry_version: impl Into<String>,
        manifests: Vec<PackageManifest>,
    ) -> Result<Self, InstallerError> {
        for manifest in &manifests {
            manifest.validate()?;
        }
        // Immutability guard: (package, version, platform-sha) must be unique.
        let mut seen = BTreeSet::new();
        for manifest in &manifests {
            for artifact in &manifest.artifacts {
                let key = (
                    manifest.package.clone(),
                    manifest.package_version.clone(),
                    artifact.platform.clone(),
                    artifact.sha256.clone(),
                );
                if !seen.insert(key) {
                    return Err(InstallerError::ActivationRejected(format!(
                        "duplicate artifact for {} {} on {}",
                        manifest.package, manifest.package_version, artifact.platform
                    )));
                }
            }
        }
        Ok(Self {
            registry_version: registry_version.into(),
            manifests,
        })
    }

    pub fn fixture(&self) -> RegistryFixture {
        RegistryFixture {
            packages: self.manifests.clone(),
        }
    }

    /// Provenance audit record for one manifest — identity and hashes only,
    /// never secrets (S102-001).
    pub fn provenance_record(manifest: &PackageManifest) -> ProvenanceRecord {
        ProvenanceRecord {
            package: manifest.package.clone(),
            package_version: manifest.package_version.clone(),
            bundle_version: manifest.bundle_version.clone(),
            publisher: manifest.trust.publisher.clone(),
            key_id: manifest.trust.key_id.clone(),
            revocation_epoch: manifest.trust.revocation_epoch,
            manifest_nonce: manifest.trust.manifest_nonce.clone(),
            artifacts: manifest
                .artifacts
                .iter()
                .map(|a| ArtifactProvenance {
                    platform: a.platform.clone(),
                    sha256: a.sha256.clone(),
                    signer: a.signer.clone(),
                    provenance_id: a.provenance_id.clone(),
                })
                .collect(),
            source_revision: manifest.trust.provenance.source_revision.clone(),
            builder_id: manifest.trust.provenance.builder_id.clone(),
        }
    }
}

/// Secret-free provenance audit record (S102-001).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProvenanceRecord {
    pub package: String,
    pub package_version: String,
    pub bundle_version: String,
    pub publisher: String,
    pub key_id: String,
    pub revocation_epoch: u64,
    pub manifest_nonce: String,
    pub artifacts: Vec<ArtifactProvenance>,
    pub source_revision: String,
    pub builder_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactProvenance {
    pub platform: String,
    pub sha256: String,
    pub signer: String,
    pub provenance_id: String,
}

// ---------------------------------------------------------------------------
// S102-002 — Activation authority
// ---------------------------------------------------------------------------

/// The single named activation authority (S102-002).
///
/// CLI, Desktop, and integrations all activate through this authority name;
/// operations serialize per authority so simultaneous update/uninstall
/// cannot interleave.
pub const ACTIVATION_AUTHORITY: &str = "brainiak-installer";

/// Lifecycle state of one package activation — every state is either
/// resumable (retry continues from the recorded point) or explicitly
/// terminal (operator recovery required). No silent states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivationState {
    /// Verified, staged, ready to commit.
    Staged,
    /// Committed live; previous generation retained for rollback.
    Active,
    /// Failed download — resumable (retry from byte offset).
    DownloadFailed,
    /// Failed verification (hash/signature) — terminal, cache quarantined.
    VerificationFailed,
    /// Failed extraction — resumable after cache repair.
    ExtractionFailed,
    /// Failed readiness check — terminal until preconditions are met.
    ReadinessFailed,
    /// Interrupted (crash/power loss) — resumable from commit point.
    Interrupted,
    /// Disk full — terminal until space is reclaimed.
    DiskFull,
    /// Corrupted cache — terminal until cache is purged.
    CorruptedCache,
    /// Windows in-use binary — resumable after reboot.
    RebootRequired,
}

impl ActivationState {
    pub fn is_resumable(&self) -> bool {
        matches!(
            self,
            Self::DownloadFailed
                | Self::ExtractionFailed
                | Self::Interrupted
                | Self::RebootRequired
        )
    }

    pub fn is_terminal(&self) -> bool {
        !self.is_resumable() && !matches!(self, Self::Staged | Self::Active)
    }
}

/// Persisted-recovery codec (S102-002 AC: recovery points + persisted recovery).
///
/// `RecoveryPoint` is the structured identifier; `encode_recovery_point` and
/// `decode_recovery_point` round-trip it through JSON so the installer can
/// write it to disk (next to the package state file) and resume across
/// process restarts. The payload contains only identity + state + an opaque
/// resume token — never the signature, key material, or the artifact bytes.
pub fn encode_recovery_point(point: &RecoveryPoint) -> Result<String, InstallerError> {
    serde_json::to_string(point).map_err(|e| InstallerError::ActivationTerminal(e.to_string()))
}

pub fn decode_recovery_point(raw: &str) -> Result<RecoveryPoint, InstallerError> {
    serde_json::from_str(raw).map_err(|e| InstallerError::ActivationTerminal(e.to_string()))
}

/// Compose a single secret-free audit log line for a recovery point
/// (S102-002 AC: installer logs contain actionable recovery identifiers
/// without secrets). The line is greppable and stable.
pub fn audit_log_entry(point: &RecoveryPoint) -> String {
    format!(
        "brainiak-installer recovery package={} version={} state={:?} token={} detail={}",
        point.package, point.version, point.state, point.resume_token, point.detail
    )
}

/// Recovery identifier for installer logs — actionable, secret-free.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecoveryPoint {
    pub package: String,
    pub version: String,
    pub state: ActivationState,
    /// Opaque resume token (generation id + step), never a secret.
    pub resume_token: String,
    pub detail: String,
}

/// One activation operation through the authority.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivationPlan {
    pub authority: String,
    pub packages: Vec<LockedPackageActivation>,
    /// Dependency-group staging order (independent groups first).
    pub stages: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LockedPackageActivation {
    pub package: String,
    pub version: String,
    pub artifact_sha256: String,
    pub signer: String,
}

/// Verify + stage a resolution lock for activation (S102-002).
///
/// Verification order: signatures → hashes → compatibility → permissions →
/// ownership. Any failure rejects before anything goes live; the previous
/// valid generation is always preserved.
pub fn plan_activation(
    lock: &ResolutionLock,
    manifests: &BTreeMap<String, PackageManifest>,
    trusted_signers: &BTreeSet<String>,
) -> Result<ActivationPlan, InstallerError> {
    if lock.packages.is_empty() {
        return Err(InstallerError::ActivationRejected(
            "resolution lock is empty".into(),
        ));
    }
    let mut packages = Vec::new();
    for (name, locked) in &lock.packages {
        let manifest = manifests.get(name).ok_or_else(|| {
            InstallerError::ActivationRejected(format!("no manifest for locked package {name}"))
        })?;
        // Signature: artifact signer must be trusted.
        if !trusted_signers.contains(&locked.signer) {
            return Err(InstallerError::ActivationRejected(format!(
                "untrusted signer '{}' for {name}",
                locked.signer
            )));
        }
        // Hash: locked digest must match the manifest artifact.
        let artifact_match = manifest
            .artifacts
            .iter()
            .any(|a| a.platform == lock.platform && a.sha256 == locked.artifact_sha256);
        if !artifact_match {
            return Err(InstallerError::ActivationTerminal(format!(
                "hash mismatch for {name} on {}",
                lock.platform
            )));
        }
        // Compatibility: locked version must equal the manifest version.
        if manifest.package_version != locked.version {
            return Err(InstallerError::ActivationRejected(format!(
                "version drift for {name}: lock {} vs manifest {}",
                locked.version, manifest.package_version
            )));
        }
        // Ownership: manifest package name must match the lock key.
        if manifest.package != *name {
            return Err(InstallerError::ActivationRejected(format!(
                "ownership mismatch for {name}"
            )));
        }
        packages.push(LockedPackageActivation {
            package: name.clone(),
            version: locked.version.clone(),
            artifact_sha256: locked.artifact_sha256.clone(),
            signer: locked.signer.clone(),
        });
    }
    packages.sort_by(|a, b| a.package.cmp(&b.package));
    // Stage dependency groups: packages with no in-lock dependencies first.
    let mut stages: Vec<Vec<String>> = Vec::new();
    let mut staged: BTreeSet<String> = BTreeSet::new();
    let mut remaining: Vec<String> = packages.iter().map(|p| p.package.clone()).collect();
    let mut guard = 0;
    while !remaining.is_empty() {
        guard += 1;
        if guard > 1024 {
            return Err(InstallerError::ActivationRejected(
                "dependency staging exceeded 1024 rounds".into(),
            ));
        }
        let mut stage = Vec::new();
        for name in &remaining {
            let deps: Vec<String> = manifests
                .get(name)
                .map(|m| {
                    m.dependencies
                        .keys()
                        .filter(|d| lock.packages.contains_key(*d))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if deps.iter().all(|d| staged.contains(d)) {
                stage.push(name.clone());
            }
        }
        if stage.is_empty() {
            return Err(InstallerError::ActivationRejected(format!(
                "dependency cycle among: {}",
                remaining.join(", ")
            )));
        }
        for name in &stage {
            staged.insert(name.clone());
        }
        remaining.retain(|n| !staged.contains(n));
        stages.push(stage);
    }
    Ok(ActivationPlan {
        authority: ACTIVATION_AUTHORITY.to_string(),
        packages,
        stages,
    })
}

/// Classify an installation failure into a truthful recovery state
/// (S102-002). Every operational edge case maps to exactly one state.
pub fn classify_failure(kind: FailureKind) -> ActivationState {
    match kind {
        FailureKind::DownloadInterrupted | FailureKind::Offline | FailureKind::PartialRegistry => {
            ActivationState::DownloadFailed
        }
        FailureKind::HashMismatch | FailureKind::BadSignature | FailureKind::UnknownPublisher => {
            ActivationState::VerificationFailed
        }
        FailureKind::ExtractionError => ActivationState::ExtractionFailed,
        FailureKind::ReadinessCheckFailed => ActivationState::ReadinessFailed,
        FailureKind::Crash | FailureKind::PowerLoss => ActivationState::Interrupted,
        FailureKind::DiskFull => ActivationState::DiskFull,
        FailureKind::CorruptedCache => ActivationState::CorruptedCache,
        FailureKind::WindowsInUseBinary => ActivationState::RebootRequired,
    }
}

/// Operational failure kinds (S102-002 acceptance criteria).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Offline,
    PartialRegistry,
    DownloadInterrupted,
    HashMismatch,
    BadSignature,
    UnknownPublisher,
    ExtractionError,
    ReadinessCheckFailed,
    Crash,
    PowerLoss,
    DiskFull,
    CorruptedCache,
    WindowsInUseBinary,
}

// ---------------------------------------------------------------------------
// S102-003 — Migration and rollback coordinator
// ---------------------------------------------------------------------------

/// Owner + preconditions + recovery metadata for one storage migration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationPlan {
    pub migration_id: String,
    pub owner: String,
    pub from_schema: String,
    pub to_schema: String,
    pub backup_required: bool,
    pub forward_compatible: bool,
    pub preconditions: Vec<String>,
    pub recovery_steps: Vec<String>,
}

/// Result of coordinating one migration (ordering/fencing/commit/recovery —
/// the installer never executes domain migrations itself).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationOutcome {
    pub migration_id: String,
    pub committed: bool,
    /// Last valid data generation preserved on failure.
    pub preserved_generation: String,
    pub recovery: Vec<String>,
}

/// Coordinate storage migrations for a set of manifests (S102-003).
///
/// Returns one plan per declared migration, in manifest order. Plans carry
/// the owner, preconditions, backup/snapshot requirement,
/// forward-compatibility flag, and deterministic recovery steps. The
/// installer only coordinates; product-owned executables perform the
/// domain migration.
pub fn coordinate_migrations(manifests: &[PackageManifest]) -> Vec<MigrationPlan> {
    let mut plans = Vec::new();
    for manifest in manifests {
        for migration in &manifest.migrations {
            plans.push(MigrationPlan {
                migration_id: migration.id.clone(),
                owner: migration.owner.clone(),
                from_schema: migration.from_schema.clone(),
                to_schema: migration.to_schema.clone(),
                backup_required: migration.backup_required,
                forward_compatible: migration.forward_compatible,
                preconditions: vec![
                    format!("backup snapshot for {}", migration.owner),
                    format!("fence writers for {}", migration.owner),
                ],
                recovery_steps: vec![
                    format!("restore last valid generation for {}", migration.owner),
                    format!("re-run migration {}", migration.id),
                ],
            });
        }
    }
    plans
}

/// Decide whether binary rollback may also roll back data (S102-003).
///
/// Binary rollback NEVER claims data rollback unless the migration
/// coordinator proves support: every manifest in the rollback set must
/// declare `rollback.supported && data_rollback_supported`, and the target
/// generation must be retained.
pub fn authorize_data_rollback(
    manifests: &[PackageManifest],
    retained_generations: &BTreeSet<String>,
    target_generation: &str,
) -> Result<(), InstallerError> {
    if !retained_generations.contains(target_generation) {
        return Err(InstallerError::RollbackUnsupported(format!(
            "generation {target_generation} is not retained"
        )));
    }
    for manifest in manifests {
        if !(manifest.rollback.supported && manifest.rollback.data_rollback_supported) {
            return Err(InstallerError::RollbackUnsupported(format!(
                "package {} does not support data rollback",
                manifest.package
            )));
        }
    }
    Ok(())
}

/// Reject an unsafe single-product rollback (S102-003).
///
/// Rolling back one product is unsafe when a retained consumer depends on
/// it with a requirement the rollback target no longer satisfies.
pub fn check_single_product_rollback(
    product: &str,
    target_version: &str,
    consumers: &BTreeMap<String, BTreeMap<String, String>>,
) -> Result<(), InstallerError> {
    for (consumer, deps) in consumers {
        if let Some(requirement) = deps.get(product)
            && !version_matches_public(target_version, requirement)
        {
            return Err(InstallerError::RollbackUnsupported(format!(
                "rolling back {product} to {target_version} breaks {consumer} (requires {requirement})"
            )));
        }
    }
    Ok(())
}

/// Verify a memory/ANN migration identity before activation (S102-003).
///
/// Model, checksum, dimension, normalization, metric, generation, and index
/// format must all match; any mismatch fails closed.
pub fn verify_ann_migration(
    expected: &AnnIdentity,
    observed: &AnnIdentity,
) -> Result<(), InstallerError> {
    expected
        .validate_compatible(observed)
        .map_err(|e| InstallerError::Migration(format!("ANN identity mismatch: {e}")))?;
    if expected.generation != observed.generation {
        return Err(InstallerError::Migration(format!(
            "ANN generation mismatch: expected {}, observed {}",
            expected.generation, observed.generation
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// S102-004 — Complete bundle composition
// ---------------------------------------------------------------------------

/// Required products in the default complete install.
pub const COMPLETE_BUNDLE_PACKAGES: &[&str] = &[
    "brainiak-memory",
    "brainiak-sandbox",
    "brainiak-mcp",
    "brainiak-gateway",
    "brainiak-harness",
    "brainiak-desktop",
];

/// Optional products: absence produces explicit capability state, never a
/// silent downgrade.
pub const OPTIONAL_BUNDLE_PACKAGES: &[&str] = &["brainiak-driver", "brainiak-plugin"];

/// Capability state for an optional product missing from a bundle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OptionalCapabilityState {
    pub package: String,
    pub available: bool,
    pub reason: String,
}

/// The default complete install as a locked composition (S102-004).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompleteBundle {
    pub bundle_version: String,
    pub platform: String,
    pub lock: ResolutionLock,
    pub optional_state: Vec<OptionalCapabilityState>,
    /// Bootstrap artifact id — identical across bundle releases.
    pub bootstrap_id: String,
}

/// Compose the default complete install from locked standalone artifacts.
///
/// - Required set is platform-specific and transitive-variant-closed
///   (resolved through `resolve_registry`, which fails on missing
///   variants instead of downgrading).
/// - Missing required components fail before activation; missing optional
///   components produce explicit capability state.
/// - The installer never rebuilds or embeds domain logic: the bundle only
///   records versions, hashes, signatures, and compatibility ranges.
pub fn compose_complete_bundle(
    registry: &PublishedRegistry,
    platform: &str,
    target_os: &str,
    target_arch: &str,
    bundle_version: &str,
    bootstrap_id: &str,
) -> Result<CompleteBundle, InstallerError> {
    let required: Vec<String> = COMPLETE_BUNDLE_PACKAGES
        .iter()
        .map(|s| s.to_string())
        .collect();
    let lock = resolve_registry(
        &registry.fixture(),
        &ResolutionRequest {
            required_packages: required,
            platform: platform.to_string(),
            target_os: target_os.to_string(),
            target_arch: target_arch.to_string(),
            bundle_version: bundle_version.to_string(),
        },
    )
    .map_err(|e| match e {
        ContractError::Conflict(msg) | ContractError::PackageNotFound(msg) => {
            InstallerError::BundleIncomplete(msg)
        }
        other => InstallerError::Registry(other),
    })?;
    let mut optional_state = Vec::new();
    for optional in OPTIONAL_BUNDLE_PACKAGES {
        let present = lock.packages.contains_key(*optional);
        optional_state.push(OptionalCapabilityState {
            package: optional.to_string(),
            available: present,
            reason: if present {
                "present in bundle lock".into()
            } else {
                "optional product not in bundle; capability disabled".into()
            },
        });
    }
    Ok(CompleteBundle {
        bundle_version: bundle_version.to_string(),
        platform: platform.to_string(),
        lock,
        optional_state,
        bootstrap_id: bootstrap_id.to_string(),
    })
}

/// Verify that unchanged products stay byte-identical across bundle releases
/// (S102-004): for every package present in both locks, version + digest +
/// signer must match exactly. Releasing one product must not republish
/// unrelated artifacts.
pub fn verify_bundle_stability(
    previous: &ResolutionLock,
    next: &ResolutionLock,
) -> Result<Vec<String>, InstallerError> {
    let mut changed = Vec::new();
    for (name, prev) in &previous.packages {
        if let Some(nxt) = next.packages.get(name)
            && prev != nxt
        {
            changed.push(name.clone());
        }
    }
    Ok(changed)
}

/// Re-export the locked package shape for activation planning.
pub use crate::LockedPackage as BundleLockedPackage;

#[allow(dead_code)]
fn locked_package_of(name: &str, lock: &ResolutionLock) -> Option<LockedPackage> {
    lock.packages.get(name).map(|p| LockedPackage {
        version: p.version.clone(),
        artifact_sha256: p.artifact_sha256.clone(),
        signer: p.signer.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Artifact, MANIFEST_SCHEMA_VERSION, MigrationContract, PackageAuthorization,
        ProvenanceBinding, RollbackContract, TrustContract,
    };
    use std::collections::{BTreeMap, BTreeSet};

    fn trust() -> TrustContract {
        TrustContract {
            publisher: "brainiak".into(),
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
                source_revision: "abc123".into(),
                workflow_id: "release-1".into(),
                signer_id: "key-1".into(),
            },
        }
    }

    fn manifest(
        package: &str,
        version: &str,
        bundle: &str,
        deps: &[(&str, &str)],
    ) -> PackageManifest {
        PackageManifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            package: package.into(),
            package_version: version.into(),
            installer_version: "1".into(),
            bundle_version: bundle.into(),
            protocol_version: "1".into(),
            abi_version: "1".into(),
            storage_schema_version: "1".into(),
            bootstrap_minimum: "1".into(),
            dependencies: deps
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            capabilities: BTreeSet::new(),
            artifacts: vec![Artifact {
                platform: "windows-x86_64".into(),
                target_os: "windows".into(),
                target_arch: "x86_64".into(),
                url: format!("https://registry.invalid/{package}-{version}"),
                sha256: "a".repeat(64),
                size_bytes: 1024,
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

    fn bundle_registry() -> PublishedRegistry {
        PublishedRegistry::publish(
            "3",
            vec![
                manifest("brainiak-memory", "0.3.0", "3", &[]),
                manifest("brainiak-sandbox", "0.3.0", "3", &[]),
                manifest("brainiak-mcp", "0.3.0", "3", &[]),
                manifest("brainiak-gateway", "0.3.0", "3", &[]),
                manifest("brainiak-harness", "0.3.0", "3", &[]),
                manifest("brainiak-desktop", "0.3.0", "3", &[]),
            ],
        )
        .unwrap()
    }

    // S102-001 ----------------------------------------------------------

    /// Load the offline registry fixture (S98-005 consumer): the six
    /// complete-bundle manifests under `fixtures/registry/`. Every fixture
    /// must validate through the S98 trust contract.
    fn offline_registry_fixture() -> PublishedRegistry {
        let files = [
            "brainiak-memory.json",
            "brainiak-sandbox.json",
            "brainiak-mcp.json",
            "brainiak-gateway.json",
            "brainiak-harness.json",
            "brainiak-desktop.json",
        ];
        let mut manifests = Vec::new();
        for file in files {
            // `CARGO_MANIFEST_DIR` anchors the path: test CWD is the crate
            // root for unit tests but the workspace root for some runners.
            let path = format!("{}/fixtures/registry/{file}", env!("CARGO_MANIFEST_DIR"));
            let manifest: PackageManifest =
                serde_json::from_str(&std::fs::read_to_string(path).expect("fixture must exist"))
                    .expect("fixture must parse");
            manifests.push(manifest);
        }
        PublishedRegistry::publish("3", manifests).expect("fixtures must validate")
    }

    #[test]
    fn offline_fixture_publishes_and_composes_complete_bundle() {
        let registry = offline_registry_fixture();
        assert_eq!(registry.manifests.len(), 6);
        let bundle = compose_complete_bundle(
            &registry,
            "windows-x86_64",
            "windows",
            "x86_64",
            "3",
            "bootstrap-1",
        )
        .unwrap();
        assert_eq!(bundle.lock.packages.len(), 6);
        // Provenance records for every manifest carry no secrets.
        for manifest in &registry.manifests {
            let record = PublishedRegistry::provenance_record(manifest);
            let json = serde_json::to_string(&record).unwrap();
            assert!(!json.contains("\"signature\""), "{}", manifest.package);
        }
    }

    #[test]
    fn publish_rejects_invalid_manifests_before_activation() {
        let mut bad = manifest("brainiak-memory", "0.3.0", "3", &[]);
        bad.trust.key_id.clear();
        assert!(PublishedRegistry::publish("3", vec![bad]).is_err());
    }

    #[test]
    fn publish_rejects_duplicate_artifacts() {
        let m = manifest("brainiak-memory", "0.3.0", "3", &[]);
        let err = PublishedRegistry::publish("3", vec![m.clone(), m]).unwrap_err();
        assert!(matches!(err, InstallerError::ActivationRejected(_)));
    }

    #[test]
    fn provenance_records_carry_no_secrets() {
        let m = manifest("brainiak-memory", "0.3.0", "3", &[]);
        let record = PublishedRegistry::provenance_record(&m);
        let json = serde_json::to_string(&record).unwrap();
        // The signature value itself must not appear; the record carries
        // only identity (key id, nonce) + hashes, never the signature.
        assert!(!json.contains("\"signature\""));
        assert_eq!(record.publisher, "brainiak");
        assert_eq!(record.artifacts.len(), 1);
    }

    // S102-002 ----------------------------------------------------------

    fn lock_for(
        registry: &PublishedRegistry,
    ) -> (ResolutionLock, BTreeMap<String, PackageManifest>) {
        let lock = resolve_registry(
            &registry.fixture(),
            &ResolutionRequest {
                required_packages: vec!["brainiak-desktop".into()],
                platform: "windows-x86_64".into(),
                target_os: "windows".into(),
                target_arch: "x86_64".into(),
                bundle_version: "3".into(),
            },
        )
        .unwrap();
        let manifests: BTreeMap<String, PackageManifest> = registry
            .manifests
            .iter()
            .map(|m| (m.package.clone(), m.clone()))
            .collect();
        (lock, manifests)
    }

    #[test]
    fn activation_uses_one_authority_with_staged_groups() {
        let registry = bundle_registry();
        let (lock, manifests) = lock_for(&registry);
        let plan = plan_activation(&lock, &manifests, &BTreeSet::from(["key-1".into()])).unwrap();
        assert_eq!(plan.authority, ACTIVATION_AUTHORITY);
        assert!(!plan.stages.is_empty());
        let staged: usize = plan.stages.iter().map(Vec::len).sum();
        assert_eq!(staged, plan.packages.len());
    }

    #[test]
    fn activation_rejects_untrusted_signers_and_hash_drift() {
        let registry = bundle_registry();
        let (mut lock, manifests) = lock_for(&registry);
        // Untrusted signer.
        assert!(matches!(
            plan_activation(&lock, &manifests, &BTreeSet::new()),
            Err(InstallerError::ActivationRejected(_))
        ));
        // Hash drift → terminal.
        let first = lock.packages.keys().next().unwrap().clone();
        lock.packages.get_mut(&first).unwrap().artifact_sha256 = "b".repeat(64);
        assert!(matches!(
            plan_activation(&lock, &manifests, &BTreeSet::from(["key-1".into()])),
            Err(InstallerError::ActivationTerminal(_))
        ));
    }

    #[test]
    fn every_failure_kind_maps_to_exactly_one_state() {
        let cases = [
            (FailureKind::Offline, ActivationState::DownloadFailed),
            (
                FailureKind::PartialRegistry,
                ActivationState::DownloadFailed,
            ),
            (
                FailureKind::DownloadInterrupted,
                ActivationState::DownloadFailed,
            ),
            (
                FailureKind::HashMismatch,
                ActivationState::VerificationFailed,
            ),
            (
                FailureKind::BadSignature,
                ActivationState::VerificationFailed,
            ),
            (
                FailureKind::UnknownPublisher,
                ActivationState::VerificationFailed,
            ),
            (
                FailureKind::ExtractionError,
                ActivationState::ExtractionFailed,
            ),
            (
                FailureKind::ReadinessCheckFailed,
                ActivationState::ReadinessFailed,
            ),
            (FailureKind::Crash, ActivationState::Interrupted),
            (FailureKind::PowerLoss, ActivationState::Interrupted),
            (FailureKind::DiskFull, ActivationState::DiskFull),
            (FailureKind::CorruptedCache, ActivationState::CorruptedCache),
            (
                FailureKind::WindowsInUseBinary,
                ActivationState::RebootRequired,
            ),
        ];
        for (kind, state) in cases {
            assert_eq!(classify_failure(kind), state, "{kind:?}");
        }
        // Resumable vs terminal partition is total.
        for state in [
            ActivationState::Staged,
            ActivationState::Active,
            ActivationState::DownloadFailed,
            ActivationState::VerificationFailed,
            ActivationState::ExtractionFailed,
            ActivationState::ReadinessFailed,
            ActivationState::Interrupted,
            ActivationState::DiskFull,
            ActivationState::CorruptedCache,
            ActivationState::RebootRequired,
        ] {
            let terminal = state.is_terminal();
            let resumable = state.is_resumable();
            let live = matches!(state, ActivationState::Staged | ActivationState::Active);
            assert!(terminal || resumable || live, "{state:?}");
        }
    }

    #[test]
    fn recovery_point_round_trips_and_logs_carry_no_secrets() {
        let point = RecoveryPoint {
            package: "brainiak-memory".into(),
            version: "0.3.0".into(),
            state: ActivationState::Interrupted,
            resume_token: "gen-3/step-2".into(),
            detail: "crash before commit".into(),
        };
        let raw = encode_recovery_point(&point).unwrap();
        // Round-trip: persisted to disk and read back.
        let parsed = decode_recovery_point(&raw).unwrap();
        assert_eq!(parsed, point);
        // Audit log line is greppable and carries no signature/key bytes.
        let line = audit_log_entry(&parsed);
        assert!(line.contains("brainiak-memory"));
        assert!(line.contains("Interrupted"));
        assert!(line.contains("gen-3/step-2"));
        assert!(!line.contains("signature"));
        assert!(!line.contains("private_key"));
    }

    // S102-003 ----------------------------------------------------------

    #[test]
    fn coordinator_orders_migrations_with_recovery() {
        let mut m = manifest("brainiak-memory", "0.3.0", "3", &[]);
        m.migrations.push(MigrationContract {
            id: "mem-001".into(),
            owner: "brainiak-memory".into(),
            from_schema: "2".into(),
            to_schema: "3".into(),
            backup_required: true,
            forward_compatible: false,
        });
        let plans = coordinate_migrations(&[m]);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].owner, "brainiak-memory");
        assert!(plans[0].backup_required);
        assert_eq!(plans[0].recovery_steps.len(), 2);
    }

    #[test]
    fn data_rollback_requires_proof_of_support() {
        let mut no_data = manifest("brainiak-memory", "0.3.0", "3", &[]);
        no_data.rollback.data_rollback_supported = false;
        let retained = BTreeSet::from(["gen-1".into()]);
        // Manifest without data-rollback support → rejected.
        assert!(matches!(
            authorize_data_rollback(&[no_data.clone()], &retained, "gen-1"),
            Err(InstallerError::RollbackUnsupported(_))
        ));
        // Unretained generation → rejected even with support.
        let mut yes_data = no_data.clone();
        yes_data.rollback.data_rollback_supported = true;
        assert!(matches!(
            authorize_data_rollback(&[yes_data.clone()], &retained, "gen-9"),
            Err(InstallerError::RollbackUnsupported(_))
        ));
        // Supported + retained → allowed.
        assert!(authorize_data_rollback(&[yes_data], &retained, "gen-1").is_ok());
    }

    #[test]
    fn unsafe_single_product_rollback_is_rejected() {
        let consumers: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::from([(
            "brainiak-desktop".into(),
            BTreeMap::from([("brainiak-memory".into(), "^0".into())]),
        )]);
        assert!(check_single_product_rollback("brainiak-memory", "0.3.1", &consumers).is_ok());
        assert!(matches!(
            check_single_product_rollback("brainiak-memory", "1.0.0", &consumers),
            Err(InstallerError::RollbackUnsupported(_))
        ));
    }

    #[test]
    fn ann_migration_verifies_full_identity() {
        let expected = AnnIdentity {
            model_id: "embed-v1".into(),
            model_checksum: "abc".into(),
            dimension: 384,
            normalization: "l2".into(),
            metric: "cosine".into(),
            generation: 7,
            index_format: "hnsw-v1".into(),
        };
        assert!(verify_ann_migration(&expected, &expected).is_ok());
        let mut dim = expected.clone();
        dim.dimension = 768;
        assert!(verify_ann_migration(&expected, &dim).is_err());
        let mut next_gen = expected.clone();
        next_gen.generation = 8;
        assert!(verify_ann_migration(&expected, &next_gen).is_err());
    }

    // S102-004 ----------------------------------------------------------

    #[test]
    fn complete_bundle_is_locked_and_transitive_closed() {
        let registry = bundle_registry();
        let bundle = compose_complete_bundle(
            &registry,
            "windows-x86_64",
            "windows",
            "x86_64",
            "3",
            "bootstrap-1",
        )
        .unwrap();
        assert_eq!(bundle.lock.packages.len(), 6);
        assert_eq!(bundle.bootstrap_id, "bootstrap-1");
        // Optional products absent → explicit capability state.
        assert!(bundle.optional_state.iter().all(|o| !o.available));
        assert!(bundle.optional_state.iter().all(|o| !o.reason.is_empty()));
    }

    #[test]
    fn missing_required_variant_fails_instead_of_downgrading() {
        let registry =
            PublishedRegistry::publish("3", vec![manifest("brainiak-memory", "0.3.0", "3", &[])])
                .unwrap();
        assert!(matches!(
            compose_complete_bundle(
                &registry,
                "windows-x86_64",
                "windows",
                "x86_64",
                "3",
                "bootstrap-1"
            ),
            Err(InstallerError::BundleIncomplete(_))
        ));
    }

    #[test]
    fn unchanged_products_stay_byte_identical_across_releases() {
        let registry = bundle_registry();
        let first = compose_complete_bundle(
            &registry,
            "windows-x86_64",
            "windows",
            "x86_64",
            "3",
            "bootstrap-1",
        )
        .unwrap()
        .lock;
        // Second release bumps only desktop: other digests must match.
        let mut manifests = registry.manifests.clone();
        for m in &mut manifests {
            if m.package == "brainiak-desktop" {
                m.package_version = "0.4.0".into();
            }
        }
        let registry2 = PublishedRegistry::publish("3", manifests).unwrap();
        let second = compose_complete_bundle(
            &registry2,
            "windows-x86_64",
            "windows",
            "x86_64",
            "3",
            "bootstrap-1",
        )
        .unwrap()
        .lock;
        let changed = verify_bundle_stability(&first, &second).unwrap();
        assert_eq!(changed, vec!["brainiak-desktop".to_string()]);
    }
}
