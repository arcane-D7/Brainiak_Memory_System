use async_trait::async_trait;
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

use crate::{ArtifactFile, ModelRecipe};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallRequest {
    pub model_id: String,
    pub recipe: ModelRecipe,
    pub destination: PathBuf,
    pub license_accepted: bool,
    pub download_consented: bool,
    pub request_id: String,
    pub cancel_requested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledArtifact {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    ConsentRequired,
    InvalidRequest(String),
    Cancelled,
    DiskSpaceInsufficient { required: u64, available: u64 },
    SizeMismatch { expected: u64, actual: u64 },
    HashMismatch { expected: String, actual: String },
    Source(String),
    Filesystem(String),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConsentRequired => {
                write!(formatter, "explicit license and download consent required")
            }
            Self::InvalidRequest(reason) => write!(formatter, "invalid install request: {reason}"),
            Self::Cancelled => write!(formatter, "model installation cancelled"),
            Self::DiskSpaceInsufficient {
                required,
                available,
            } => write!(
                formatter,
                "insufficient disk space: required {required} bytes, available {available} bytes"
            ),
            Self::SizeMismatch { expected, actual } => write!(
                formatter,
                "artifact size mismatch: expected {expected} bytes, got {actual} bytes"
            ),
            Self::HashMismatch { expected, actual } => write!(
                formatter,
                "artifact SHA-256 mismatch: expected {expected}, got {actual}"
            ),
            Self::Source(reason) => write!(formatter, "artifact source failed: {reason}"),
            Self::Filesystem(reason) => {
                write!(formatter, "artifact filesystem operation failed: {reason}")
            }
        }
    }
}

impl std::error::Error for InstallError {}

#[async_trait]
pub trait ArtifactSource: Send + Sync {
    async fn download(&self, artifact: &ArtifactFile)
    -> std::result::Result<Vec<u8>, InstallError>;
}

pub trait FreeSpaceProvider: Send + Sync {
    fn available_bytes(&self, path: &Path) -> std::io::Result<u64>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FilesystemFreeSpace;

impl FreeSpaceProvider for FilesystemFreeSpace {
    fn available_bytes(&self, path: &Path) -> std::io::Result<u64> {
        let probe = if path.exists() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        fs2::available_space(probe)
    }
}

pub struct ModelInstaller<S, F = FilesystemFreeSpace> {
    source: S,
    free_space: F,
}

impl<S> ModelInstaller<S, FilesystemFreeSpace> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            free_space: FilesystemFreeSpace,
        }
    }
}

impl<S, F> ModelInstaller<S, F>
where
    S: ArtifactSource,
    F: FreeSpaceProvider,
{
    pub fn with_free_space_provider<G>(self, free_space: G) -> ModelInstaller<S, G> {
        ModelInstaller {
            source: self.source,
            free_space,
        }
    }

    pub async fn install(
        &self,
        request: &InstallRequest,
    ) -> std::result::Result<Vec<InstalledArtifact>, InstallError> {
        validate_request(request)?;
        if !request.license_accepted || !request.download_consented {
            return Err(InstallError::ConsentRequired);
        }
        if request.cancel_requested {
            return Err(InstallError::Cancelled);
        }
        let required = request
            .recipe
            .artifacts
            .iter()
            .map(|artifact| artifact.size_bytes)
            .try_fold(0u64, u64::checked_add)
            .ok_or_else(|| InstallError::InvalidRequest("artifact sizes overflow".to_string()))?;
        let available = self
            .free_space
            .available_bytes(&request.destination)
            .map_err(|error| InstallError::Filesystem(error.to_string()))?;
        if available < required {
            return Err(InstallError::DiskSpaceInsufficient {
                required,
                available,
            });
        }

        let temporary = temporary_destination(&request.destination, &request.request_id)?;
        std::fs::create_dir_all(&temporary)
            .map_err(|error| InstallError::Filesystem(error.to_string()))?;
        let result = self.install_to_temporary(request, &temporary).await;
        match result {
            Ok(artifacts) => {
                if request.cancel_requested {
                    remove_directory(&temporary);
                    return Err(InstallError::Cancelled);
                }
                if request.destination.exists() {
                    remove_directory(&temporary);
                    return Err(InstallError::Filesystem(
                        "destination already exists".to_string(),
                    ));
                }
                std::fs::rename(&temporary, &request.destination)
                    .map_err(|error| InstallError::Filesystem(error.to_string()))?;
                Ok(artifacts
                    .into_iter()
                    .map(|artifact| InstalledArtifact {
                        path: request.destination.join(
                            artifact
                                .path
                                .strip_prefix(&temporary)
                                .unwrap_or(&artifact.path),
                        ),
                        bytes: artifact.bytes,
                        sha256: artifact.sha256,
                    })
                    .collect())
            }
            Err(error) => {
                remove_directory(&temporary);
                Err(error)
            }
        }
    }

    async fn install_to_temporary(
        &self,
        request: &InstallRequest,
        temporary: &Path,
    ) -> std::result::Result<Vec<InstalledArtifact>, InstallError> {
        let mut installed = Vec::with_capacity(request.recipe.artifacts.len());
        for artifact in &request.recipe.artifacts {
            if request.cancel_requested {
                return Err(InstallError::Cancelled);
            }
            let bytes = self.source.download(artifact).await?;
            if bytes.len() as u64 != artifact.size_bytes {
                return Err(InstallError::SizeMismatch {
                    expected: artifact.size_bytes,
                    actual: bytes.len() as u64,
                });
            }
            let actual = hex_sha256(&bytes);
            if !actual.eq_ignore_ascii_case(&artifact.sha256) {
                return Err(InstallError::HashMismatch {
                    expected: artifact.sha256.clone(),
                    actual,
                });
            }
            let path = safe_join(temporary, &artifact.path)?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| InstallError::Filesystem(error.to_string()))?;
            }
            std::fs::write(&path, &bytes)
                .map_err(|error| InstallError::Filesystem(error.to_string()))?;
            installed.push(InstalledArtifact {
                path,
                bytes: bytes.len() as u64,
                sha256: actual,
            });
        }
        Ok(installed)
    }
}

fn validate_request(request: &InstallRequest) -> std::result::Result<(), InstallError> {
    if request.model_id.trim().is_empty() {
        return Err(InstallError::InvalidRequest(
            "model ID is empty".to_string(),
        ));
    }
    if request.recipe.model_id != request.model_id {
        return Err(InstallError::InvalidRequest(
            "recipe model does not match request model".to_string(),
        ));
    }
    if request.request_id.trim().is_empty() || request.request_id.contains(['/', '\\', '\0']) {
        return Err(InstallError::InvalidRequest(
            "request ID is empty or unsafe".to_string(),
        ));
    }
    if request.recipe.artifacts.is_empty() {
        return Err(InstallError::InvalidRequest(
            "recipe contains no local artifacts".to_string(),
        ));
    }
    Ok(())
}

fn temporary_destination(
    destination: &Path,
    request_id: &str,
) -> std::result::Result<PathBuf, InstallError> {
    let parent = destination.parent().ok_or_else(|| {
        InstallError::InvalidRequest("destination has no parent directory".to_string())
    })?;
    Ok(parent.join(format!(
        ".{}.{}.partial",
        destination
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
        request_id
    )))
}

fn safe_join(root: &Path, relative: &str) -> std::result::Result<PathBuf, InstallError> {
    let path = Path::new(relative);
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
        || relative.contains('\\')
        || relative.contains('\0')
    {
        return Err(InstallError::InvalidRequest(format!(
            "unsafe artifact path '{relative}'"
        )));
    }
    Ok(root.join(path))
}

fn remove_directory(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HardwareRequirements, ModelFormat, ResourceEstimate, RuntimeRequirement};
    use std::sync::Arc;
    use tempfile::tempdir;

    #[derive(Clone)]
    struct FixtureSource {
        bytes: Arc<Vec<u8>>,
    }

    #[async_trait]
    impl ArtifactSource for FixtureSource {
        async fn download(
            &self,
            _artifact: &ArtifactFile,
        ) -> std::result::Result<Vec<u8>, InstallError> {
            Ok(self.bytes.as_ref().clone())
        }
    }

    struct FixedSpace(u64);

    impl FreeSpaceProvider for FixedSpace {
        fn available_bytes(&self, _path: &Path) -> std::io::Result<u64> {
            Ok(self.0)
        }
    }

    fn recipe(bytes: &[u8], path: &str) -> ModelRecipe {
        ModelRecipe {
            id: "recipe".to_string(),
            model_id: "model".to_string(),
            format: ModelFormat::Onnx,
            revision: "revision".to_string(),
            runtime: RuntimeRequirement {
                name: "onnxruntime".to_string(),
                minimum_version: None,
            },
            execution_providers: vec!["cpu".to_string()],
            artifacts: vec![ArtifactFile {
                path: path.to_string(),
                sha256: hex_sha256(bytes),
                size_bytes: bytes.len() as u64,
                source_url: None,
            }],
            download: ResourceEstimate {
                bytes: bytes.len() as u64,
                provenance: "test".to_string(),
            },
            installed: ResourceEstimate {
                bytes: bytes.len() as u64,
                provenance: "test".to_string(),
            },
            peak_ram: ResourceEstimate {
                bytes: bytes.len() as u64,
                provenance: "test".to_string(),
            },
            hardware: HardwareRequirements {
                cpu: true,
                ..Default::default()
            },
            smoke_test: None,
            test_levels: vec![],
            setup_hint: None,
        }
    }

    fn make_request(recipe: ModelRecipe, destination: PathBuf) -> InstallRequest {
        InstallRequest {
            model_id: "model".to_string(),
            recipe,
            destination,
            license_accepted: true,
            download_consented: true,
            request_id: "request-1".to_string(),
            cancel_requested: false,
        }
    }

    #[tokio::test]
    async fn install_verifies_hash_and_atomically_renames() {
        let bytes = b"model-data".to_vec();
        let directory = tempdir().unwrap();
        let destination = directory.path().join("installed");
        let installer = ModelInstaller::new(FixtureSource {
            bytes: Arc::new(bytes.clone()),
        })
        .with_free_space_provider(FixedSpace(1024));
        let installed = installer
            .install(&make_request(
                recipe(&bytes, "model.onnx"),
                destination.clone(),
            ))
            .await
            .unwrap();
        assert_eq!(installed.len(), 1);
        assert_eq!(
            std::fs::read(destination.join("model.onnx")).unwrap(),
            bytes
        );
        assert!(
            !directory
                .path()
                .join(".installed.request-1.partial")
                .exists()
        );
    }

    #[tokio::test]
    async fn install_requires_both_consents_before_source_access() {
        let bytes = b"model-data".to_vec();
        let directory = tempdir().unwrap();
        let installer = ModelInstaller::new(FixtureSource {
            bytes: Arc::new(bytes.clone()),
        });
        let mut request = make_request(
            recipe(&bytes, "model.onnx"),
            directory.path().join("installed"),
        );
        request.download_consented = false;
        assert_eq!(
            installer.install(&request).await.unwrap_err(),
            InstallError::ConsentRequired
        );
        assert!(!directory.path().join("installed").exists());
    }

    #[tokio::test]
    async fn install_rejects_hash_size_space_and_path_failures() {
        let bytes = b"model-data".to_vec();
        let directory = tempdir().unwrap();
        let installer = ModelInstaller::new(FixtureSource {
            bytes: Arc::new(b"wrong".to_vec()),
        })
        .with_free_space_provider(FixedSpace(1));
        let mut request = make_request(
            recipe(&bytes, "model.onnx"),
            directory.path().join("installed"),
        );
        assert!(matches!(
            installer.install(&request).await,
            Err(InstallError::DiskSpaceInsufficient { .. })
        ));
        request = make_request(
            recipe(b"wrong", "../escape"),
            directory.path().join("installed"),
        );
        let installer = ModelInstaller::new(FixtureSource {
            bytes: Arc::new(b"wrong".to_vec()),
        })
        .with_free_space_provider(FixedSpace(1024));
        assert!(matches!(
            installer.install(&request).await,
            Err(InstallError::InvalidRequest(_))
        ));
        request = make_request(
            recipe(&bytes, "model.onnx"),
            directory.path().join("installed"),
        );
        assert!(matches!(
            installer.install(&request).await,
            Err(InstallError::SizeMismatch { .. })
        ));
    }

    #[tokio::test]
    async fn cancelled_install_leaves_no_partial_directory() {
        let bytes = b"model-data".to_vec();
        let directory = tempdir().unwrap();
        let installer = ModelInstaller::new(FixtureSource {
            bytes: Arc::new(bytes.clone()),
        });
        let mut request = make_request(
            recipe(&bytes, "model.onnx"),
            directory.path().join("installed"),
        );
        request.cancel_requested = true;
        assert_eq!(
            installer.install(&request).await.unwrap_err(),
            InstallError::Cancelled
        );
        assert!(!directory.path().join("installed").exists());
    }
}
