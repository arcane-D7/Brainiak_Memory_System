//! backup handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Backup
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct BackupRequest {
    workspace_id: String,
}

pub(crate) async fn run_backup(
    State(state): State<SharedState>,
    Json(req): Json<BackupRequest>,
) -> ApiResult<Value> {
    let key_path = state.base_dir.join("secrets").join("backup.key");
    let key = brainiak_backup::load_or_create_backup_key(&key_path)?;
    let nonce = brainiak_backup::generate_nonce();
    let ws_memory = state
        .base_dir
        .join("workspaces")
        .join(&req.workspace_id)
        .join("memory.json");
    let payload = std::fs::read(ws_memory).unwrap_or_else(|_| b"{}".to_vec());
    let (manifest, encrypted) =
        brainiak_backup::create_backup_payload(&req.workspace_id, &payload, &key, &nonce)?;
    let blob = brainiak_backup::export_encrypted_base64(&encrypted);
    let backup_dir = state.base_dir.join("backups");
    std::fs::create_dir_all(&backup_dir)?;
    let save = serde_json::to_vec_pretty(&json!({ "manifest": manifest, "payload": blob }))?;
    // Uniquely-named archive (preserves history).
    std::fs::write(backup_dir.join(format!("{}.json", manifest.id)), &save)?;
    // Latest-pointer so CLI restore finds it without specifying a backup ID.
    std::fs::write(
        backup_dir.join(format!("{}_latest.json", req.workspace_id)),
        &save,
    )?;
    Ok(Json(
        json!({ "backup_id": manifest.id, "workspace": req.workspace_id }),
    ))
}

// ---------------------------------------------------------------------------
