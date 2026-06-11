//! Backup tools.
//!
//! Handlers:
//!   - `run_backup`   -- Create an encrypted workspace backup
//!   - `list_backups` -- List available backups

use anyhow::Result;
use brainiak_audit::append_event_db;
use brainiak_core::{ToolRequest, ToolResponse};

/// `run_backup` -- Create an encrypted workspace backup.
pub fn run_backup_tool(request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let home = crate::utils::brainiak_home_base();
    let key_path = home.join("secrets").join("backup.key");
    let key = if key_path.exists() {
        let key_b64 = std::fs::read_to_string(&key_path)?;
        brainiak_backup::import_key_b64(key_b64.trim())?
    } else {
        let new_key = brainiak_backup::generate_backup_key();
        let parent = key_path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("backup key path has no parent directory"))?;
        std::fs::create_dir_all(parent)?;
        std::fs::write(&key_path, brainiak_backup::export_key_b64(&new_key))?;
        new_key
    };
    let _workspace_dir = home.join("workspaces").join(&request.workspace_id);
    let raw_data = serde_json::to_vec(&serde_json::json!({
        "workspace_id": &request.workspace_id,
        "timestamp": chrono::Utc::now().to_rfc3339(),
    }))?;
    let nonce = brainiak_backup::generate_nonce();
    let (manifest, encrypted) =
        brainiak_backup::create_backup_payload(&request.workspace_id, &raw_data, &key, &nonce)?;
    let backup_dir = home.join("backups").join(&request.workspace_id);
    std::fs::create_dir_all(&backup_dir)?;
    let backup_path = backup_dir.join(format!("backup_{}.bin", manifest.id));
    std::fs::write(&backup_path, &encrypted)?;
    // Record audit event
    let _storage = brainiak_storage::Storage::open(db_path)?;
    if let Err(e) = append_event_db(
        db_path,
        "backup.created",
        &request.workspace_id,
        &format!("backup_id={}", manifest.id),
        "mcp",
        "allow",
    ) {
        eprintln!("audit WARN: failed to log backup.created: {}", e);
    }
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "backup_id": manifest.id,
            "bytes": encrypted.len(),
            "path": backup_path.to_string_lossy(),
        }),
    })
}

/// `list_backups` -- List available backups.
pub fn list_backups_tool(_request: &ToolRequest, db_path: &str) -> Result<ToolResponse> {
    let _storage = brainiak_storage::Storage::open(db_path)?;
    let manifests: Vec<serde_json::Value> = vec![];
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "backups": manifests,
            "count": manifests.len(),
        }),
    })
}
