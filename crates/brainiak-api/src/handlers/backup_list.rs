//! backup_list handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Backup list / restore
// ---------------------------------------------------------------------------

pub(crate) async fn list_backups(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let backup_dir = state.base_dir.join("backups");
    let mut backups: Vec<Value> = vec![];
    if backup_dir.exists()
        && let Ok(entries) = std::fs::read_dir(&backup_dir)
    {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            if name.starts_with(id.as_str())
                && name.ends_with(".json")
                && !name.ends_with("_latest.json")
                && let Ok(raw) = std::fs::read_to_string(&path)
                && let Ok(val) = serde_json::from_str::<Value>(&raw)
                && let Some(manifest) = val.get("manifest")
            {
                backups.push(manifest.clone());
            }
        }
    }
    backups.sort_by(|a, b| {
        let a = a["created_at"].as_str().unwrap_or("");
        let b = b["created_at"].as_str().unwrap_or("");
        b.cmp(a)
    });
    let count = backups.len();
    Ok(Json(serde_json::json!({
        "backups": backups,
        "count": count,
        "workspace_id": id
    })))
}

#[derive(Deserialize)]
pub(crate) struct RestoreBackupRequest {
    backup_id: Option<String>,
}

pub(crate) async fn restore_backup(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
    Json(req): Json<RestoreBackupRequest>,
) -> ApiResult<Value> {
    let backup_dir = state.base_dir.join("backups");
    let backup_file = if let Some(ref backup_id) = req.backup_id {
        // SEC: backup_id is interpolated into a filesystem path — reject anything
        // that is not a plain UUID (blocks traversal like "..\..\secrets\x").
        let is_uuid = uuid::Uuid::parse_str(backup_id).is_ok();
        if !is_uuid {
            return Err(ApiError(anyhow::anyhow!(
                "invalid backup_id: expected UUID"
            )));
        }
        backup_dir.join(format!("{backup_id}.json"))
    } else {
        backup_dir.join(format!("{id}_latest.json"))
    };
    if !backup_file.exists() {
        return Err(ApiError(anyhow::anyhow!("backup file not found")));
    }
    let raw = std::fs::read_to_string(&backup_file)?;
    let val: Value = serde_json::from_str(&raw)?;
    let payload_b64 = val["payload"]
        .as_str()
        .ok_or_else(|| ApiError(anyhow::anyhow!("invalid backup: missing payload")))?;
    let manifest: brainiak_backup::BackupManifest = serde_json::from_value(val["manifest"].clone())
        .map_err(|e| ApiError(anyhow::anyhow!("invalid backup manifest: {e}")))?;
    let key_path = state.base_dir.join("secrets").join("backup.key");
    let key = brainiak_backup::load_or_create_backup_key(&key_path)?;
    let encrypted = brainiak_backup::import_encrypted_base64(payload_b64)?;
    let restored = brainiak_backup::restore_with_manifest(&manifest, &encrypted, &key)?;
    let ws_memory_dir = state.base_dir.join("workspaces").join(&id);
    std::fs::create_dir_all(&ws_memory_dir)?;
    std::fs::write(ws_memory_dir.join("memory.json"), &restored)?;
    Ok(Json(serde_json::json!({
        "restored": true,
        "workspace_id": id,
        "backup_id": manifest.id,
        "bytes": restored.len(),
    })))
}
