use crate::{MemoryError, Result, VectorIndex};
use brainiak_models::VectorSpaceManifest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnnGeneration {
    pub generation: u64,
    pub manifest: VectorSpaceManifest,
    pub vector_index: VectorIndex,
    pub tombstones: HashSet<String>,
    #[serde(default)]
    pub graph_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnGenerationPointer {
    pub generation: u64,
    pub manifest_hash: String,
}

#[derive(Debug, Clone)]
pub struct AnnGenerationStore {
    root: PathBuf,
    cache: Arc<RwLock<HashMap<u64, AnnGeneration>>>,
}

impl AnnGenerationStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    fn generation_path(&self, generation: u64) -> PathBuf {
        self.root.join(format!("generation-{generation}.json"))
    }

    fn pointer_path(&self) -> PathBuf {
        self.root.join("current.json")
    }

    pub fn stage(
        &self,
        generation: u64,
        manifest: VectorSpaceManifest,
        vector_index: VectorIndex,
        tombstones: HashSet<String>,
    ) -> Result<AnnGeneration> {
        manifest
            .validate()
            .map_err(|error| MemoryError::IndexError(error.to_string()))?;
        if generation == 0 {
            return Err(MemoryError::IndexError(
                "ANN generation must be greater than zero".to_string(),
            ));
        }
        if manifest.index_generation != generation {
            return Err(MemoryError::IndexError(format!(
                "ANN generation {generation} does not match manifest generation {}",
                manifest.index_generation
            )));
        }
        vector_index
            .validate_dimension(manifest.dimension)
            .map_err(|error| MemoryError::IndexError(error.to_string()))?;
        let mut vector_index = vector_index;
        vector_index.rebuild_ann();
        let graph_file = if vector_index.is_ann_ready() {
            let graph_file = format!("generation-{generation}.hnsw");
            let graph_path = self.root.join(&graph_file);
            let graph_temp = graph_path.with_extension("hnsw.tmp");
            vector_index.save_ann(&graph_temp)?;
            std::fs::rename(graph_temp, graph_path)?;
            Some(graph_file)
        } else {
            None
        };
        let artifact = AnnGeneration {
            generation,
            manifest,
            vector_index,
            tombstones,
            graph_file,
        };
        let path = self.generation_path(generation);
        let temp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec(&artifact)?;
        std::fs::write(&temp, bytes)?;
        std::fs::rename(temp, path)?;
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(generation, artifact.clone());
        }
        Ok(artifact)
    }

    pub fn activate(&self, generation: u64) -> Result<AnnGenerationPointer> {
        let artifact = self.load_generation(generation)?.ok_or_else(|| {
            MemoryError::NotFound(format!("ANN generation {generation} is not staged"))
        })?;
        let pointer = AnnGenerationPointer {
            generation,
            manifest_hash: manifest_hash(&artifact.manifest)?,
        };
        let temp = self.pointer_path().with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec(&pointer)?)?;
        std::fs::rename(temp, self.pointer_path())?;
        Ok(pointer)
    }

    pub fn current(&self) -> Result<Option<AnnGeneration>> {
        let Ok(bytes) = std::fs::read(self.pointer_path()) else {
            return Ok(None);
        };
        let pointer: AnnGenerationPointer = serde_json::from_slice(&bytes)?;
        let Some(artifact) = self.load_generation(pointer.generation)? else {
            return Ok(None);
        };
        if manifest_hash(&artifact.manifest)? != pointer.manifest_hash {
            return Ok(None);
        }
        Ok(Some(artifact))
    }

    pub fn search_current(&self, query: &[f32], k: usize) -> Result<Vec<(String, f32)>> {
        let Some(artifact) = self.current()? else {
            return Ok(Vec::new());
        };
        Ok(artifact
            .vector_index
            .search(query, k.saturating_add(artifact.tombstones.len()))
            .into_iter()
            .filter(|(id, _)| !artifact.tombstones.contains(id))
            .take(k)
            .collect())
    }

    pub fn load_generation(&self, generation: u64) -> Result<Option<AnnGeneration>> {
        if let Ok(cache) = self.cache.read()
            && let Some(artifact) = cache.get(&generation)
        {
            return Ok(Some(artifact.clone()));
        }
        let Ok(bytes) = std::fs::read(self.generation_path(generation)) else {
            return Ok(None);
        };
        let mut artifact: AnnGeneration = serde_json::from_slice(&bytes)?;
        if artifact.generation != generation || artifact.manifest.index_generation != generation {
            return Err(MemoryError::IndexError(
                "ANN generation artifact identity is inconsistent".to_string(),
            ));
        }
        artifact
            .vector_index
            .validate_dimension(artifact.manifest.dimension)
            .map_err(|error| MemoryError::IndexError(error.to_string()))?;
        if let Some(graph_file) = &artifact.graph_file {
            let graph_path = self.root.join(graph_file);
            if !graph_path.is_file() {
                return Err(MemoryError::IndexError(format!(
                    "ANN graph artifact is missing for generation {generation}"
                )));
            }
            artifact.vector_index = VectorIndex::load_ann(graph_path)?;
        }
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(generation, artifact.clone());
        }
        Ok(Some(artifact))
    }

    pub fn delete_vector(&self, generation: u64, id: &str) -> Result<()> {
        let mut artifact = self.load_generation(generation)?.ok_or_else(|| {
            MemoryError::NotFound(format!("ANN generation {generation} is not staged"))
        })?;
        artifact.tombstones.insert(id.to_string());
        self.stage(
            artifact.generation,
            artifact.manifest,
            artifact.vector_index,
            artifact.tombstones,
        )?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.root
    }
}

fn manifest_hash(manifest: &VectorSpaceManifest) -> Result<String> {
    let bytes = serde_json::to_vec(manifest)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn manifest(generation: u64) -> VectorSpaceManifest {
        VectorSpaceManifest {
            schema_version: 1,
            vector_space_id: "space".to_string(),
            workspace_id: "workspace".to_string(),
            project_id: None,
            provider_id: "provider".to_string(),
            provider_kind: "native".to_string(),
            model_id: "model".to_string(),
            model_revision: "revision".to_string(),
            quantization: None,
            dimension: 2,
            data_type: "f32".to_string(),
            pooling: "last_token".to_string(),
            normalization: "l2".to_string(),
            distance_metric: "cosine".to_string(),
            instruction_template: None,
            chunking_revision: "chunk".to_string(),
            parser_revision: "parser".to_string(),
            index_generation: generation,
        }
    }

    #[test]
    fn failed_pointer_swap_preserves_previous_generation() {
        let directory = tempfile::tempdir().unwrap();
        let store = AnnGenerationStore::open(directory.path()).unwrap();
        let mut first = VectorIndex::new();
        first.insert("a".to_string(), vec![1.0, 0.0]);
        store.stage(1, manifest(1), first, HashSet::new()).unwrap();
        store.activate(1).unwrap();
        let mut second = VectorIndex::new();
        second.insert("b".to_string(), vec![0.0, 1.0]);
        store.stage(2, manifest(2), second, HashSet::new()).unwrap();
        let current = store.current().unwrap().unwrap();
        assert_eq!(current.generation, 1);
        store.activate(2).unwrap();
        assert_eq!(store.current().unwrap().unwrap().generation, 2);
    }

    #[test]
    fn manifest_hash_changes_when_vector_identity_changes() {
        let first = manifest(1);
        let mut second = first.clone();
        second.model_revision = "revision-2".to_string();
        assert_ne!(
            manifest_hash(&first).unwrap(),
            manifest_hash(&second).unwrap()
        );
    }

    #[test]
    fn generation_reloads_graph_after_store_restart() {
        let directory = tempfile::tempdir().unwrap();
        let store = AnnGenerationStore::open(directory.path()).unwrap();
        let mut index = VectorIndex::new();
        index.insert("a".to_string(), vec![1.0, 0.0]);
        index.insert("b".to_string(), vec![0.0, 1.0]);
        index.insert("c".to_string(), vec![-1.0, 0.0]);
        store.stage(1, manifest(1), index, HashSet::new()).unwrap();
        store.activate(1).unwrap();
        drop(store);

        let reopened = AnnGenerationStore::open(directory.path()).unwrap();
        let current = reopened.current().unwrap().unwrap();
        assert!(current.vector_index.is_ann_ready());
        assert_eq!(current.vector_index.len(), 3);
        let results = reopened.search_current(&[1.0, 0.0], 1).unwrap();
        assert_eq!(results[0].0, "a");
    }

    #[test]
    fn ann_top_k_recall_matches_exact_search_for_fixture() {
        let directory = tempfile::tempdir().unwrap();
        let store = AnnGenerationStore::open(directory.path()).unwrap();
        let vectors = [
            ("a", vec![1.0, 0.0]),
            ("b", vec![0.9, 0.1]),
            ("c", vec![0.0, 1.0]),
            ("d", vec![-1.0, 0.0]),
        ];
        let mut index = VectorIndex::new();
        for (id, vector) in vectors {
            index.insert(id.to_string(), vector);
        }
        let query = [1.0, 0.0];
        let exact = index.search(&query, 2);
        store.stage(1, manifest(1), index, HashSet::new()).unwrap();
        store.activate(1).unwrap();
        let ann = store.search_current(&query, 2).unwrap();
        assert_eq!(
            ann.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            exact.iter().map(|(id, _)| id).collect::<Vec<_>>()
        );
    }

    #[test]
    fn tombstones_are_persisted_and_excluded_from_search() {
        let directory = tempfile::tempdir().unwrap();
        let store = AnnGenerationStore::open(directory.path()).unwrap();
        let mut index = VectorIndex::new();
        index.insert("a".to_string(), vec![1.0, 0.0]);
        index.insert("b".to_string(), vec![0.0, 1.0]);
        store.stage(1, manifest(1), index, HashSet::new()).unwrap();
        store.activate(1).unwrap();
        store.delete_vector(1, "a").unwrap();
        drop(store);

        let reopened = AnnGenerationStore::open(directory.path()).unwrap();
        let current = reopened.current().unwrap().unwrap();
        assert!(current.tombstones.contains("a"));
        assert!(
            reopened
                .search_current(&[1.0, 0.0], 2)
                .unwrap()
                .iter()
                .all(|(id, _)| id != "a")
        );
    }

    #[test]
    fn incomplete_graph_artifact_fails_closed_after_restart() {
        let directory = tempfile::tempdir().unwrap();
        let store = AnnGenerationStore::open(directory.path()).unwrap();
        let mut index = VectorIndex::new();
        index.insert("a".to_string(), vec![1.0, 0.0]);
        index.insert("b".to_string(), vec![0.0, 1.0]);
        let artifact = store.stage(1, manifest(1), index, HashSet::new()).unwrap();
        store.activate(1).unwrap();
        let graph_file = artifact.graph_file.unwrap();
        std::fs::remove_file(directory.path().join(graph_file)).unwrap();
        drop(store);

        let reopened = AnnGenerationStore::open(directory.path()).unwrap();
        assert!(reopened.current().is_err());
    }
}
