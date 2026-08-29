use crate::{Result, Storage, StorageError};
use brainiak_models::{ModelDescriptor, ModelRecipe};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledModelState {
    pub model_id: String,
    pub recipe_id: String,
    pub revision: String,
    pub install_path: Option<String>,
    pub downloaded: bool,
    pub verified: bool,
    pub installed: bool,
    pub enabled: bool,
    pub failed: bool,
    pub failure_code: Option<String>,
    pub failure_detail: Option<String>,
    pub accepted_license: Option<String>,
    pub updated_at: String,
}

impl Storage {
    pub fn list_model_descriptors(&self) -> Result<Vec<ModelDescriptor>> {
        let mut statement = self
            .conn
            .prepare("SELECT descriptor_json FROM model_descriptors ORDER BY model_id")?;
        let rows = statement.query_map([], |row| {
            let json: String = row.get(0)?;
            serde_json::from_str(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn list_model_recipes(&self) -> Result<Vec<ModelRecipe>> {
        let mut statement = self
            .conn
            .prepare("SELECT recipe_json FROM model_recipes ORDER BY model_id, recipe_id")?;
        let rows = statement.query_map([], |row| {
            let json: String = row.get(0)?;
            serde_json::from_str(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn list_installed_model_states(&self) -> Result<Vec<InstalledModelState>> {
        let mut statement = self
            .conn
            .prepare("SELECT state_json FROM installed_models ORDER BY model_id, recipe_id")?;
        let rows = statement.query_map([], |row| {
            let json: String = row.get(0)?;
            serde_json::from_str(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn save_model_descriptor(&self, descriptor: &ModelDescriptor) -> Result<()> {
        descriptor
            .validate()
            .map_err(|error| StorageError::QueryFailed(error.to_string()))?;
        let json = serde_json::to_string(descriptor)?;
        self.conn.execute(
            "INSERT INTO model_descriptors(model_id, descriptor_json, descriptor_revision, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(model_id) DO UPDATE SET
               descriptor_json=excluded.descriptor_json,
               descriptor_revision=excluded.descriptor_revision,
               updated_at=excluded.updated_at",
            params![
                descriptor.id,
                json,
                "descriptor-v1",
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn save_model_recipe(&self, recipe: &ModelRecipe) -> Result<()> {
        let descriptor = self
            .get_model_descriptor(&recipe.model_id)?
            .ok_or_else(|| StorageError::NotFound(recipe.model_id.clone()))?;
        recipe
            .validate(&descriptor)
            .map_err(|error| StorageError::QueryFailed(error.to_string()))?;
        let json = serde_json::to_string(recipe)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO model_recipes(recipe_id, model_id, revision, recipe_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(recipe_id) DO UPDATE SET
               model_id=excluded.model_id,
               revision=excluded.revision,
               recipe_json=excluded.recipe_json,
               updated_at=excluded.updated_at",
            params![recipe.id, recipe.model_id, recipe.revision, json, now],
        )?;
        for artifact in &recipe.artifacts {
            self.conn.execute(
                "INSERT INTO model_artifacts(recipe_id, path, sha256, size_bytes, verification_status)
                 VALUES (?1, ?2, ?3, ?4, 'pending')
                 ON CONFLICT(recipe_id, path) DO UPDATE SET
                   sha256=excluded.sha256,
                   size_bytes=excluded.size_bytes,
                   verification_status='pending'",
                params![recipe.id, artifact.path, artifact.sha256, artifact.size_bytes as i64],
            )?;
        }
        Ok(())
    }

    pub fn get_model_descriptor(&self, model_id: &str) -> Result<Option<ModelDescriptor>> {
        let mut statement = self
            .conn
            .prepare("SELECT descriptor_json FROM model_descriptors WHERE model_id=?1")?;
        let mut rows = statement.query(params![model_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let json: String = row.get(0)?;
        Ok(Some(serde_json::from_str(&json)?))
    }

    pub fn get_model_recipe(&self, recipe_id: &str) -> Result<Option<ModelRecipe>> {
        let mut statement = self
            .conn
            .prepare("SELECT recipe_json FROM model_recipes WHERE recipe_id=?1")?;
        let mut rows = statement.query(params![recipe_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let json: String = row.get(0)?;
        Ok(Some(serde_json::from_str(&json)?))
    }

    pub fn get_latest_model_recipe(&self, model_id: &str) -> Result<Option<ModelRecipe>> {
        let mut statement = self.conn.prepare(
            "SELECT recipe_json FROM model_recipes
             WHERE model_id=?1 ORDER BY updated_at DESC LIMIT 1",
        )?;
        let mut rows = statement.query(params![model_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let json: String = row.get(0)?;
        Ok(Some(serde_json::from_str(&json)?))
    }

    pub fn set_installed_model_state(&self, state: &InstalledModelState) -> Result<()> {
        if state.model_id.trim().is_empty() || state.recipe_id.trim().is_empty() {
            return Err(StorageError::QueryFailed(
                "model and recipe IDs must not be empty".to_string(),
            ));
        }
        if state.verified && !state.downloaded {
            return Err(StorageError::QueryFailed(
                "verified state requires downloaded state".to_string(),
            ));
        }
        if state.installed && !state.verified {
            return Err(StorageError::QueryFailed(
                "installed state requires verified state".to_string(),
            ));
        }
        if state.enabled && !state.installed {
            return Err(StorageError::QueryFailed(
                "enabled state requires installed state".to_string(),
            ));
        }
        if state.failed && state.failure_code.is_none() {
            return Err(StorageError::QueryFailed(
                "failed state requires a failure code".to_string(),
            ));
        }
        let json = serde_json::to_string(state)?;
        self.conn.execute(
            "INSERT INTO installed_models(
               model_id, recipe_id, revision, install_path, downloaded, verified, installed,
               enabled, failed, failure_code, failure_detail, accepted_license, state_json, updated_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(model_id, recipe_id) DO UPDATE SET
               revision=excluded.revision,
               install_path=excluded.install_path,
               downloaded=excluded.downloaded,
               verified=excluded.verified,
               installed=excluded.installed,
               enabled=excluded.enabled,
               failed=excluded.failed,
               failure_code=excluded.failure_code,
               failure_detail=excluded.failure_detail,
               accepted_license=excluded.accepted_license,
               state_json=excluded.state_json,
               updated_at=excluded.updated_at",
            params![
                state.model_id,
                state.recipe_id,
                state.revision,
                state.install_path,
                state.downloaded as i64,
                state.verified as i64,
                state.installed as i64,
                state.enabled as i64,
                state.failed as i64,
                state.failure_code,
                state.failure_detail,
                state.accepted_license,
                json,
                state.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_installed_model_state(
        &self,
        model_id: &str,
        recipe_id: &str,
    ) -> Result<Option<InstalledModelState>> {
        let mut statement = self.conn.prepare(
            "SELECT state_json FROM installed_models WHERE model_id=?1 AND recipe_id=?2",
        )?;
        let mut rows = statement.query(params![model_id, recipe_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let json: String = row.get(0)?;
        Ok(Some(serde_json::from_str(&json)?))
    }

    pub fn delete_installed_model_state(&self, model_id: &str, recipe_id: &str) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM installed_models WHERE model_id=?1 AND recipe_id=?2",
            params![model_id, recipe_id],
        )? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_models::default_model_catalog;
    use tempfile::NamedTempFile;

    fn descriptor_and_recipe() -> (ModelDescriptor, ModelRecipe) {
        let entry = default_model_catalog().entries.into_iter().next().unwrap();
        let recipe = entry.recipes.into_iter().next().unwrap();
        (entry.descriptor, recipe)
    }

    #[test]
    fn descriptor_recipe_and_state_survive_restart() {
        let file = NamedTempFile::new().unwrap();
        let path = file.path().to_string_lossy().to_string();
        let (descriptor, recipe) = descriptor_and_recipe();
        let state = InstalledModelState {
            model_id: descriptor.id.clone(),
            recipe_id: recipe.id.clone(),
            revision: recipe.revision.clone(),
            install_path: Some("models/test".to_string()),
            downloaded: true,
            verified: true,
            installed: true,
            enabled: true,
            failed: false,
            failure_code: None,
            failure_detail: None,
            accepted_license: Some("Apache-2.0".to_string()),
            updated_at: Utc::now().to_rfc3339(),
        };
        {
            let storage = Storage::open(&path).unwrap();
            storage.save_model_descriptor(&descriptor).unwrap();
            storage.save_model_recipe(&recipe).unwrap();
            storage.set_installed_model_state(&state).unwrap();
        }
        let storage = Storage::open(&path).unwrap();
        assert_eq!(
            storage.get_model_descriptor(&descriptor.id).unwrap(),
            Some(descriptor)
        );
        assert_eq!(storage.get_model_recipe(&recipe.id).unwrap(), Some(recipe));
        assert_eq!(
            storage
                .get_installed_model_state(&state.model_id, &state.recipe_id)
                .unwrap(),
            Some(state)
        );
    }

    #[test]
    fn state_machine_rejects_invalid_transitions() {
        let storage = Storage::open(":memory:").unwrap();
        let invalid = InstalledModelState {
            model_id: "model".to_string(),
            recipe_id: "recipe".to_string(),
            revision: "rev".to_string(),
            install_path: None,
            downloaded: false,
            verified: true,
            installed: false,
            enabled: false,
            failed: false,
            failure_code: None,
            failure_detail: None,
            accepted_license: None,
            updated_at: Utc::now().to_rfc3339(),
        };
        assert!(storage.set_installed_model_state(&invalid).is_err());
        let failed = InstalledModelState {
            downloaded: true,
            verified: false,
            failed: true,
            failure_code: None,
            ..invalid
        };
        assert!(storage.set_installed_model_state(&failed).is_err());
    }

    #[test]
    fn missing_descriptor_prevents_recipe_persistence() {
        let storage = Storage::open(":memory:").unwrap();
        let (_, recipe) = descriptor_and_recipe();
        assert!(storage.save_model_recipe(&recipe).is_err());
    }
}
