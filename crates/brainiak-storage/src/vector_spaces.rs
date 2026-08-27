use crate::{Result, Storage, StorageError};
use brainiak_models::VectorSpaceManifest;
use chrono::Utc;
use rusqlite::params;

impl Storage {
    /// Persist one complete vector-space identity.
    pub fn save_vector_space_manifest(&self, manifest: &VectorSpaceManifest) -> Result<()> {
        manifest
            .validate()
            .map_err(|error| StorageError::QueryFailed(error.to_string()))?;
        let manifest_json = serde_json::to_string(manifest)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO vector_space_manifests(
                vector_space_id, workspace_id, project_id, provider_id, provider_kind,
                model_id, model_revision, quantization, dimension, data_type, pooling,
                normalization, distance_metric, instruction_template, chunking_revision,
                parser_revision, index_generation, schema_version, manifest_json,
                created_at, updated_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,
                       COALESCE((SELECT created_at FROM vector_space_manifests WHERE vector_space_id=?1), ?20), ?20)
             ON CONFLICT(vector_space_id) DO UPDATE SET
                workspace_id=excluded.workspace_id,
                project_id=excluded.project_id,
                provider_id=excluded.provider_id,
                provider_kind=excluded.provider_kind,
                model_id=excluded.model_id,
                model_revision=excluded.model_revision,
                quantization=excluded.quantization,
                dimension=excluded.dimension,
                data_type=excluded.data_type,
                pooling=excluded.pooling,
                normalization=excluded.normalization,
                distance_metric=excluded.distance_metric,
                instruction_template=excluded.instruction_template,
                chunking_revision=excluded.chunking_revision,
                parser_revision=excluded.parser_revision,
                index_generation=excluded.index_generation,
                schema_version=excluded.schema_version,
                manifest_json=excluded.manifest_json,
                updated_at=excluded.updated_at",
            params![
                manifest.vector_space_id,
                manifest.workspace_id,
                manifest.project_id,
                manifest.provider_id,
                manifest.provider_kind,
                manifest.model_id,
                manifest.model_revision,
                manifest.quantization,
                manifest.dimension as i64,
                manifest.data_type,
                manifest.pooling,
                manifest.normalization,
                manifest.distance_metric,
                manifest.instruction_template,
                manifest.chunking_revision,
                manifest.parser_revision,
                manifest.index_generation as i64,
                manifest.schema_version as i64,
                manifest_json,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn get_vector_space_manifest(
        &self,
        vector_space_id: &str,
    ) -> Result<Option<VectorSpaceManifest>> {
        let mut statement = self
            .conn
            .prepare("SELECT manifest_json FROM vector_space_manifests WHERE vector_space_id=?1")?;
        let mut rows = statement.query(params![vector_space_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let json: String = row.get(0)?;
        let manifest = serde_json::from_str(&json).map_err(StorageError::Serde)?;
        Ok(Some(manifest))
    }

    pub fn list_vector_space_manifests(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<VectorSpaceManifest>> {
        let mut statement = self.conn.prepare(
            "SELECT manifest_json FROM vector_space_manifests
             WHERE workspace_id=?1 ORDER BY updated_at DESC",
        )?;
        let rows = statement.query_map(params![workspace_id], |row| {
            let json: String = row.get(0)?;
            serde_json::from_str::<VectorSpaceManifest>(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_vector_space_manifest(&self, vector_space_id: &str) -> Result<bool> {
        let deleted = self.conn.execute(
            "DELETE FROM vector_space_manifests WHERE vector_space_id=?1",
            params![vector_space_id],
        )?;
        Ok(deleted == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, workspace_id: &str, dimension: usize) -> VectorSpaceManifest {
        VectorSpaceManifest {
            schema_version: 1,
            vector_space_id: id.to_string(),
            workspace_id: workspace_id.to_string(),
            project_id: None,
            provider_id: "local".to_string(),
            provider_kind: "onnx".to_string(),
            model_id: "qwen3".to_string(),
            model_revision: "rev-1".to_string(),
            quantization: Some("int8".to_string()),
            dimension,
            data_type: "f32".to_string(),
            pooling: "last_token".to_string(),
            normalization: "l2".to_string(),
            distance_metric: "cosine".to_string(),
            instruction_template: None,
            chunking_revision: "chunk-1".to_string(),
            parser_revision: "parser-1".to_string(),
            index_generation: 1,
        }
    }

    #[test]
    fn manifest_round_trip_and_update_are_atomic() {
        let storage = Storage::open(":memory:").unwrap();
        let mut original = manifest("space-1", "workspace-1", 512);
        storage.save_vector_space_manifest(&original).unwrap();
        assert_eq!(
            storage.get_vector_space_manifest("space-1").unwrap(),
            Some(original.clone())
        );

        original.index_generation = 2;
        storage.save_vector_space_manifest(&original).unwrap();
        assert_eq!(
            storage
                .get_vector_space_manifest("space-1")
                .unwrap()
                .unwrap()
                .index_generation,
            2
        );
    }

    #[test]
    fn manifests_are_isolated_by_workspace_and_delete_reports_presence() {
        let storage = Storage::open(":memory:").unwrap();
        storage
            .save_vector_space_manifest(&manifest("space-a", "workspace-a", 512))
            .unwrap();
        storage
            .save_vector_space_manifest(&manifest("space-b", "workspace-b", 1024))
            .unwrap();
        assert_eq!(
            storage
                .list_vector_space_manifests("workspace-a")
                .unwrap()
                .len(),
            1
        );
        assert!(storage.delete_vector_space_manifest("space-a").unwrap());
        assert!(!storage.delete_vector_space_manifest("space-a").unwrap());
    }

    #[test]
    fn invalid_manifest_is_rejected_before_storage() {
        let storage = Storage::open(":memory:").unwrap();
        let invalid = manifest("space-invalid", "workspace", 0);
        let error = storage.save_vector_space_manifest(&invalid).unwrap_err();
        assert!(error.to_string().contains("dimension"));
        assert!(
            storage
                .get_vector_space_manifest("space-invalid")
                .unwrap()
                .is_none()
        );
    }
}
