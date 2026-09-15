//! ToolContext: what a wasm tool sees about its request.
//!
//! Parsed from the request JSON the host passes in. Permissions are echoed
//! from the manifest by the host so the SDK can fail fast when a tool uses
//! an undeclared capability (the host enforces the real boundary).

use crate::hostfn::HostCallError;

/// Permissions the host granted to this plugin invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    FsRead,
    FsWrite,
    Net,
    Exec,
    Storage,
}

/// The per-invocation context passed to every tool handler.
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub workspace_id: String,
    pub project_id: Option<String>,
    /// Request id (for audit attribution).
    pub request_id: String,
    /// Permissions granted by the host for this module.
    pub granted: Vec<Permission>,
}

impl ToolContext {
    pub fn from_request(request: &serde_json::Value) -> Self {
        let granted = request
            .get("granted")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        Self {
            workspace_id: request
                .get("workspace_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            project_id: request
                .get("project_id")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            request_id: request
                .get("request_id")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            granted,
        }
    }

    /// SDK-side permission check (defense in depth; the host enforces too).
    pub fn require(&self, permission: Permission) -> Result<(), HostCallError> {
        if self.granted.contains(&permission) {
            Ok(())
        } else {
            Err(HostCallError::PermissionDenied(format!(
                "module did not declare permission {permission:?} (requested by {})",
                self.request_id
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_request_and_permissions() {
        let req = serde_json::json!({
            "workspace_id": "ws1",
            "project_id": "p1",
            "request_id": "r42",
            "granted": ["fs_read", "storage"]
        });
        let ctx = ToolContext::from_request(&req);
        assert_eq!(ctx.workspace_id, "ws1");
        assert_eq!(ctx.project_id.as_deref(), Some("p1"));
        assert!(ctx.granted.contains(&Permission::FsRead));
        assert!(ctx.require(Permission::Storage).is_ok());
        assert!(ctx.require(Permission::Exec).is_err());
    }

    #[test]
    fn defaults_on_sparse_request() {
        let ctx = ToolContext::from_request(&serde_json::json!({}));
        assert_eq!(ctx.workspace_id, "");
        assert_eq!(ctx.request_id, "unknown");
        assert!(ctx.granted.is_empty());
    }
}
