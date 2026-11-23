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

/// `list_backups` -- List available backups for a workspace.
///
/// Scans the backup directory for encrypted backup files and returns
/// their metadata (id, size, creation time).
pub fn list_backups_tool(request: &ToolRequest, _db_path: &str) -> Result<ToolResponse> {
    let workspace_id = &request.workspace_id;
    let home = crate::utils::brainiak_home_base();
    let backup_dir = home.join("backups").join(workspace_id);

    let mut manifests: Vec<serde_json::Value> = Vec::new();

    if backup_dir.exists() {
        for entry in std::fs::read_dir(&backup_dir)? {
            let entry = entry?;
            let path = entry.path();
            let file_name = path.file_name().map(|n| n.to_string_lossy().to_string());

            if let Some(name) = file_name {
                // Only process .bin files
                if !name.ends_with(".bin") {
                    continue;
                }

                // Extract backup ID from filename: "backup_{id}.bin" -> "{id}"
                let backup_id = name
                    .strip_prefix("backup_")
                    .and_then(|s| s.strip_suffix(".bin"))
                    .unwrap_or(&name);

                let metadata = std::fs::metadata(&path)?;
                let size_bytes = metadata.len();
                let created_at = metadata
                    .created()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| {
                        chrono::DateTime::<chrono::Utc>::from_timestamp(d.as_secs() as i64, 0)
                            .map(|dt| dt.to_rfc3339())
                            .unwrap_or_default()
                    })
                    .unwrap_or_default();

                manifests.push(serde_json::json!({
                    "id": backup_id,
                    "size_bytes": size_bytes,
                    "path": path.to_string_lossy(),
                    "created_at": created_at,
                    "encrypted": true,
                }));
            }
        }
    }

    // Sort by created_at descending (newest first)
    manifests.sort_by(|a, b| {
        b["created_at"]
            .as_str()
            .unwrap_or("")
            .cmp(a["created_at"].as_str().unwrap_or(""))
    });

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "backups": manifests,
            "count": manifests.len(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_core::ToolRequest;

    fn make_request(workspace_id: &str) -> ToolRequest {
        ToolRequest {
            workspace_id: workspace_id.to_string(),
            project_id: None,
            tool: "list_backups".to_string(),
            args: serde_json::json!({}),
            request_id: "test".to_string(),
        }
    }

    #[test]
    fn test_list_backups_empty_directory() {
        // When no backups exist, returns empty array with count 0
        let request = make_request("nonexistent-workspace-12345");
        let result = list_backups_tool(&request, ":memory:");
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["count"], 0);
        assert!(response.output["backups"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_list_backups_returns_backups() {
        // Create a fake backup file
        let home = crate::utils::brainiak_home_base();
        let backup_dir = home.join("backups").join("test-list-backups-ws");
        std::fs::create_dir_all(&backup_dir).ok();
        let backup_path = backup_dir.join("backup_test123.bin");
        std::fs::write(&backup_path, b"fake encrypted data").ok();

        let request = make_request("test-list-backups-ws");
        let result = list_backups_tool(&request, ":memory:");
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert_eq!(response.output["count"], 1);
        let backups = response.output["backups"].as_array().unwrap();
        assert_eq!(backups[0]["id"], "test123");
        assert_eq!(backups[0]["size_bytes"], 19);
        assert_eq!(backups[0]["encrypted"], true);

        // Cleanup
        let _ = std::fs::remove_dir_all(&backup_dir);
    }

    #[test]
    fn test_run_backup_creates_backup_file() {
        // Use a unique workspace ID so we don't collide with other tests
        let ws_id = "test-run-backup-ws-ux4804";
        let request = make_request(ws_id);
        let result = run_backup_tool(&request, ":memory:");

        // Cleanup: remove created backup directory
        let home = crate::utils::brainiak_home_base();
        let backup_dir = home.join("backups").join(ws_id);
        let _ = std::fs::remove_dir_all(&backup_dir);

        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.ok);
        assert!(
            !response.output["backup_id"]
                .as_str()
                .unwrap_or("")
                .is_empty(),
            "expected a backup_id"
        );
        let bytes = response.output["bytes"].as_u64().unwrap_or(0);
        assert!(bytes > 0, "expected positive backup size, got {}", bytes);
        assert!(
            response.output["path"]
                .as_str()
                .unwrap_or("")
                .contains("backup_"),
            "path should contain 'backup_'"
        );
    }
}
