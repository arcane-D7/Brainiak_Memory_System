use crate::{Storage, StoredModelProvider};
use anyhow::Result;
use brainiak_core::RemoteModelProviderConfig;
use chrono::Utc;
use rusqlite::params;

impl Storage {
    // --- model_providers ---

    pub fn save_model_provider(&self, p: &StoredModelProvider) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO model_providers(id,kind,base_url,chat_path,models_path,api_key_secret_ref,default_model,config_json,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, base_url=excluded.base_url,
               chat_path=excluded.chat_path, models_path=excluded.models_path,
               api_key_secret_ref=excluded.api_key_secret_ref, default_model=excluded.default_model,
               config_json=excluded.config_json, updated_at=excluded.updated_at",
            params![
                p.id, p.kind, p.base_url, p.chat_path, p.models_path,
                p.api_key_secret_ref, p.default_model, p.config_json,
                p.created_at, now,
            ],
        )?;
        Ok(())
    }

    pub fn get_model_provider(&self, id: &str) -> Result<Option<StoredModelProvider>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,kind,base_url,chat_path,models_path,api_key_secret_ref,default_model,config_json,created_at,updated_at
             FROM model_providers WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(StoredModelProvider {
                id: row.get(0)?,
                kind: row.get(1)?,
                base_url: row.get(2)?,
                chat_path: row.get(3)?,
                models_path: row.get(4)?,
                api_key_secret_ref: row.get(5)?,
                default_model: row.get(6)?,
                config_json: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_model_providers(&self) -> Result<Vec<StoredModelProvider>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,kind,base_url,chat_path,models_path,api_key_secret_ref,default_model,config_json,created_at,updated_at
             FROM model_providers ORDER BY created_at",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(StoredModelProvider {
                id: row.get(0)?,
                kind: row.get(1)?,
                base_url: row.get(2)?,
                chat_path: row.get(3)?,
                models_path: row.get(4)?,
                api_key_secret_ref: row.get(5)?,
                default_model: row.get(6)?,
                config_json: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_model_provider(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM model_providers WHERE id=?1", params![id])?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Shared conversion helpers
// ---------------------------------------------------------------------------

/// Serialize a [`RemoteModelProviderConfig`] into a [`StoredModelProvider`] row.
pub fn provider_config_to_stored(config: &RemoteModelProviderConfig) -> StoredModelProvider {
    let kind_str = serde_json::to_string(&config.kind)
        .unwrap_or_default()
        .trim_matches('"')
        .to_string();
    StoredModelProvider {
        id: config.id.clone(),
        kind: kind_str,
        base_url: config.base_url.clone(),
        chat_path: config.chat_path.clone(),
        models_path: config.models_path.clone(),
        api_key_secret_ref: config.api_key_secret_ref.clone(),
        default_model: config.default_model.clone(),
        config_json: serde_json::to_string(config).unwrap_or_default(),
        created_at: config.created_at.to_rfc3339(),
        updated_at: chrono::Utc::now().to_rfc3339(),
    }
}

/// Deserialize a [`StoredModelProvider`] row back into a
/// [`RemoteModelProviderConfig`].  Returns `None` if the stored `config_json`
/// is malformed.
pub fn stored_to_provider_config(
    stored: &StoredModelProvider,
) -> Option<RemoteModelProviderConfig> {
    serde_json::from_str(&stored.config_json).ok()
}
