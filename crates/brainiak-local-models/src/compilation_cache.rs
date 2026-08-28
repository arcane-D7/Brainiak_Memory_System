use crate::RuntimeError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilationCacheKey {
    pub model_id: String,
    pub model_revision: String,
    pub quantization: Option<String>,
    pub provider: String,
    pub provider_version: String,
    pub driver_version: String,
    pub device: String,
    pub input_shape: Vec<usize>,
    pub vector_space_id: String,
    pub dimension: usize,
    pub pooling: String,
    pub normalization: String,
}

impl CompilationCacheKey {
    pub fn validate(&self) -> Result<(), RuntimeError> {
        for (name, value) in [
            ("model_id", self.model_id.as_str()),
            ("model_revision", self.model_revision.as_str()),
            ("provider", self.provider.as_str()),
            ("provider_version", self.provider_version.as_str()),
            ("driver_version", self.driver_version.as_str()),
            ("device", self.device.as_str()),
            ("vector_space_id", self.vector_space_id.as_str()),
            ("pooling", self.pooling.as_str()),
            ("normalization", self.normalization.as_str()),
        ] {
            if value.trim().is_empty() {
                return Err(RuntimeError::InvalidRequest(format!(
                    "compilation cache {name} must not be empty"
                )));
            }
        }
        if self.input_shape.is_empty() || self.input_shape.contains(&0) || self.dimension == 0 {
            return Err(RuntimeError::InvalidRequest(
                "compilation cache shape and dimension must be non-zero".to_string(),
            ));
        }
        Ok(())
    }

    pub fn cache_id(&self) -> Result<String, RuntimeError> {
        self.validate()?;
        let encoded = serde_json::to_vec(self)
            .map_err(|error| RuntimeError::InvalidRequest(error.to_string()))?;
        let digest = Sha256::digest(encoded);
        Ok(format!("{:x}", digest))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilationArtifact {
    pub cache_id: String,
    pub key: CompilationCacheKey,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompilationCacheOutcome {
    Hit { duration_ms: u64 },
    Miss { duration_ms: u64 },
    RebuiltCorrupt { duration_ms: u64 },
}

pub struct CompilationCache {
    root: PathBuf,
}

impl CompilationCache {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RuntimeError> {
        let root = root.into();
        fs::create_dir_all(&root).map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        Ok(Self { root })
    }

    fn artifact_path(&self, cache_id: &str) -> PathBuf {
        self.root.join(format!("{cache_id}.json"))
    }

    pub fn load(
        &self,
        key: &CompilationCacheKey,
    ) -> Result<Option<(CompilationArtifact, CompilationCacheOutcome)>, RuntimeError> {
        let started = Instant::now();
        let cache_id = key.cache_id()?;
        let path = self.artifact_path(&cache_id);
        let Ok(data) = fs::read(&path) else {
            return Ok(Some((
                CompilationArtifact {
                    cache_id,
                    key: key.clone(),
                    payload: Vec::new(),
                },
                CompilationCacheOutcome::Miss {
                    duration_ms: started.elapsed().as_millis() as u64,
                },
            )));
        };
        let artifact = match serde_json::from_slice::<CompilationArtifact>(&data) {
            Ok(artifact) if artifact.cache_id == cache_id && artifact.key == *key => artifact,
            Ok(_) | Err(_) => {
                let _ = fs::remove_file(&path);
                return Ok(Some((
                    CompilationArtifact {
                        cache_id,
                        key: key.clone(),
                        payload: Vec::new(),
                    },
                    CompilationCacheOutcome::RebuiltCorrupt {
                        duration_ms: started.elapsed().as_millis() as u64,
                    },
                )));
            }
        };
        Ok(Some((
            artifact,
            CompilationCacheOutcome::Hit {
                duration_ms: started.elapsed().as_millis() as u64,
            },
        )))
    }

    pub fn store(
        &self,
        key: &CompilationCacheKey,
        payload: &[u8],
    ) -> Result<CompilationArtifact, RuntimeError> {
        let cache_id = key.cache_id()?;
        let artifact = CompilationArtifact {
            cache_id: cache_id.clone(),
            key: key.clone(),
            payload: payload.to_vec(),
        };
        let path = self.artifact_path(&cache_id);
        let temp_path = path.with_extension("json.tmp");
        let data = serde_json::to_vec(&artifact)
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        fs::write(&temp_path, data).map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        fs::rename(&temp_path, &path)
            .map_err(|error| RuntimeError::LoadFailed(error.to_string()))?;
        Ok(artifact)
    }

    pub fn path(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> CompilationCacheKey {
        CompilationCacheKey {
            model_id: "qwen3".to_string(),
            model_revision: "revision-1".to_string(),
            quantization: Some("int8".to_string()),
            provider: "openvino".to_string(),
            provider_version: "2026.1".to_string(),
            driver_version: "31.0".to_string(),
            device: "NPU0".to_string(),
            input_shape: vec![1, 128],
            vector_space_id: "space-1".to_string(),
            dimension: 1024,
            pooling: "last_token".to_string(),
            normalization: "l2".to_string(),
        }
    }

    #[test]
    fn cache_key_changes_for_device_specific_inputs() {
        let mut other = key();
        other.device = "GPU0".to_string();
        assert_ne!(key().cache_id().unwrap(), other.cache_id().unwrap());
    }

    #[test]
    fn cache_reuses_artifact_after_new_cache_instance() {
        let directory = tempfile::tempdir().unwrap();
        let cache = CompilationCache::open(directory.path()).unwrap();
        cache.store(&key(), b"compiled").unwrap();
        let restarted = CompilationCache::open(directory.path()).unwrap();
        let (artifact, outcome) = restarted.load(&key()).unwrap().unwrap();
        assert_eq!(artifact.payload, b"compiled");
        assert!(matches!(outcome, CompilationCacheOutcome::Hit { .. }));
    }

    #[test]
    fn corrupt_cache_is_removed_and_can_be_rebuilt() {
        let directory = tempfile::tempdir().unwrap();
        let cache = CompilationCache::open(directory.path()).unwrap();
        let id = key().cache_id().unwrap();
        fs::write(cache.artifact_path(&id), b"corrupt").unwrap();
        let (_, outcome) = cache.load(&key()).unwrap().unwrap();
        assert!(matches!(
            outcome,
            CompilationCacheOutcome::RebuiltCorrupt { .. }
        ));
        cache.store(&key(), b"rebuilt").unwrap();
        let (artifact, outcome) = cache.load(&key()).unwrap().unwrap();
        assert_eq!(artifact.payload, b"rebuilt");
        assert!(matches!(outcome, CompilationCacheOutcome::Hit { .. }));
    }
}
