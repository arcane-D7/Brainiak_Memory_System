//! Brainiak MCP — File operation and staging tools.
//!
//! This module contains the MCP tools related to file operations and health checks:
//!   - `preview_patch`       – Preview a diff/patch with staging
//!   - `read_file`           – Read workspace file contents
//!   - `write_file`          – Write content to a workspace file
//!   - `apply_patch`         – Apply a unified diff patch to a file
//!   - `run_health_checks`   – Run language-specific health checks

use crate::{
    apply_patch_to_staging, apply_unified_diff, get_str_param, promote_staging_to_real, staging_dir,
};
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use std::{fs, path::Path, process::Command};

/// `preview_patch` – Previews a diff/patch showing lines affected before applying.
///
/// Returns a `staging_id` and suggested `health_checks` for validate-before-apply flow.
pub fn preview_patch_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let patch = request
        .args
        .get("patch")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    // Extract files from patch
    let mut files_in_patch: Vec<String> = Vec::new();
    let mut additions = 0usize;
    let mut deletions = 0usize;
    let mut is_destructive = false;
    let mut protected_paths_affected = false;

    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            let fname = rest.to_string();
            files_in_patch.push(fname);
        } else if line.starts_with("+++ /dev/null")
            || line.starts_with("deleted file mode")
            || line.starts_with("rename from ")
            || line.starts_with("rename to ")
        {
            is_destructive = true;
        } else if line.starts_with("diff --git a/") || line.starts_with("--- a/") {
            let lower = line.to_lowercase();
            if lower.contains(".env")
                || lower.contains("/.ssh/")
                || lower.contains(".key")
                || lower.contains(".pem")
                || lower.contains("cargo.lock")
                || lower.contains("package-lock")
                || lower.contains("pnpm-lock")
            {
                protected_paths_affected = true;
            }
        } else if line.starts_with('+') && !line.starts_with("+++") {
            additions += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            deletions += 1;
        }
    }

    // Generate staging_id
    let staging_id = format!("staging-{}", chrono::Utc::now().timestamp_millis());
    let staging_path = staging_dir(&staging_id);
    fs::create_dir_all(&staging_path)?;

    // Copy original files to staging
    for file in &files_in_patch {
        let original = fs::read_to_string(file).unwrap_or_default();
        let staged = staging_path.join(file);
        if let Some(parent) = staged.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(staging_path.join(file), original)?;
    }

    // Apply patch in staging
    for file in &files_in_patch {
        if let Err(e) = apply_patch_to_staging(&staging_id, file, patch) {
            eprintln!("staging WARN: failed to apply patch to {}: {}", file, e);
        }
    }

    // Detect project type and suggest health checks
    let mut health_checks: Vec<serde_json::Value> = Vec::new();
    let has_cargo = files_in_patch.iter().any(|f| f.contains("Cargo.toml"))
        || fs::metadata(staging_path.join("Cargo.toml")).is_ok();
    let has_package = fs::metadata(staging_path.join("package.json")).is_ok();

    if has_cargo {
        health_checks.push(serde_json::json!({"name": "cargo_check", "command": "cargo check"}));
        health_checks.push(
            serde_json::json!({"name": "cargo_test_no_run", "command": "cargo test --no-run"}),
        );
    } else if has_package {
        let tool = if fs::metadata(staging_path.join("pnpm-lock.yaml")).is_ok() {
            "pnpm"
        } else {
            "npm"
        };
        health_checks.push(
            serde_json::json!({"name": "typecheck", "command": format!("{} typecheck", tool)}),
        );
        health_checks
            .push(serde_json::json!({"name": "lint", "command": format!("{} lint", tool)}));
    }

    let requires_approval = is_destructive || protected_paths_affected || deletions > 50;

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "staging_id": staging_id,
            "staging_path": staging_path.to_string_lossy(),
            "files_affected": files_in_patch,
            "additions": additions,
            "deletions": deletions,
            "is_destructive": is_destructive,
            "requires_approval": requires_approval,
            "protected_paths_affected": protected_paths_affected,
            "health_checks": health_checks,
            "line_count": patch.lines().count(),
            "summary": format!("{} file(s) staged, +{} -{} lines{}", files_in_patch.len(), additions, deletions,
                if is_destructive { " [DESTRUCTIVE]" } else { "" }),
        }),
    })
}

/// `read_file` – Read the contents of a workspace file with optional offset and limit.
pub fn read_file_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    // Security: reject absolute paths outside workspace or paths with .. traversal
    let path = Path::new(file_path);
    if path.is_absolute() || file_path.contains("..") {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "invalid_path",
                "message": "file_path must be relative and not contain '.."
            }),
        });
    }
    // Protected paths check
    let lower = file_path.to_lowercase();
    if lower.contains(".env")
        || lower.contains("/.ssh/")
        || lower.ends_with(".key")
        || lower.ends_with(".pem")
    {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "protected_path",
                "message": "reading protected paths requires approval"
            }),
        });
    }
    let content = match fs::read_to_string(file_path) {
        Ok(c) => c,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "read_error",
                    "message": format!("failed to read {}: {}", file_path, e)
                }),
            });
        }
    };
    let lines: Vec<&str> = content.lines().collect();
    let offset = request
        .args
        .get("offset")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let max_lines = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(100) as usize;
    let end = (offset + max_lines).min(lines.len());
    let selected = &lines[offset..end];
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "file_path": file_path,
            "content": selected.join("\n"),
            "lines_read": selected.len(),
            "total_lines": lines.len(),
            "truncated": end < lines.len(),
            "offset": offset,
        }),
    })
}

/// `write_file` – Write content to a workspace file. Protected paths require approval.
pub fn write_file_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    let content = get_str_param(request, "content")?;
    // Security checks
    let path = Path::new(file_path);
    if path.is_absolute() || file_path.contains("..") {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "invalid_path",
                "message": "file_path must be relative and not contain '.."
            }),
        });
    }
    let lower = file_path.to_lowercase();
    if lower.contains(".env")
        || lower.contains("/.ssh/")
        || lower.ends_with(".key")
        || lower.ends_with(".pem")
        || lower.ends_with("cargo.lock")
        || lower.contains("package-lock")
        || lower.contains("pnpm-lock")
    {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "protected_path",
                "message": "writing to protected paths requires approval"
            }),
        });
    }
    let create_if_missing = request
        .args
        .get("create_if_missing")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if !create_if_missing && !Path::new(file_path).exists() {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "file_not_found",
                "message": format!("file does not exist: {}", file_path)
            }),
        });
    }
    // Create parent directory if needed
    if let Some(parent) = Path::new(file_path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::write(file_path, content) {
        Ok(_) => Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "written": true,
                "file_path": file_path,
                "bytes_written": content.len(),
            }),
        }),
        Err(e) => Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "write_error",
                "message": format!("failed to write {}: {}", file_path, e)
            }),
        }),
    }
}

/// `apply_patch` – Apply a unified diff patch to a specific file.
///
/// Supports staging_id for validate-before-apply flow and health_token for
/// validation.
pub fn apply_patch_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let patch = get_str_param(request, "patch")?;
    let file_path = get_str_param(request, "file_path")?;
    // Validate path
    if Path::new(file_path).is_absolute() || file_path.contains("..") {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "invalid_path",
                "message": "file_path must be relative and not contain '.."
            }),
        });
    }
    let lower = file_path.to_lowercase();
    if lower.contains(".env")
        || lower.contains("/.ssh/")
        || lower.ends_with(".key")
        || lower.ends_with(".pem")
        || lower.ends_with("cargo.lock")
        || lower.contains("package-lock")
        || lower.contains("pnpm-lock")
    {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "protected_path",
                "message": "patching protected paths requires approval"
            }),
        });
    }

    // Health token validation
    let health_token = request.args.get("health_token").and_then(|v| v.as_str());
    if let Some(token) = health_token {
        if !token.starts_with("health-") {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_health_token",
                    "message": "health_token must start with 'health-'"
                }),
            });
        }
        let ts_str = &token["health-".len()..];
        if let Ok(ts) = ts_str.parse::<i64>() {
            let now = chrono::Utc::now().timestamp();
            if (now - ts).abs() > 3600 {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "expired_health_token",
                        "message": "health_token expired (>3600s)"
                    }),
                });
            }
        }
    }

    // Staging-based promotion
    let staging_id = request.args.get("staging_id").and_then(|v| v.as_str());
    if let Some(sid) = staging_id {
        let files = vec![file_path.to_string()];
        match promote_staging_to_real(sid, &files) {
            Ok(_) => {
                return Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "applied": true,
                        "file_path": file_path,
                        "staging_id": sid,
                        "promoted": true,
                    }),
                });
            }
            Err(e) => {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "promotion_failed",
                        "message": format!("failed to promote staging to real: {}", e)
                    }),
                });
            }
        }
    }

    // Direct patch apply is disallowed unless BRAINIAK_ALLOW_DIRECT_PATCH env var is set.
    let allow_direct = std::env::var("BRAINIAK_ALLOW_DIRECT_PATCH")
        .map(|v| !v.is_empty() && v != "0" && v.to_lowercase() != "false")
        .unwrap_or(false);
    if allow_direct {
        eprintln!(
            "brainiak-mcp: WARNING — direct patch apply via BRAINIAK_ALLOW_DIRECT_PATCH env override"
        );
        let original = match fs::read_to_string(file_path) {
            Ok(c) => c,
            Err(e) => {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "read_error",
                        "message": format!("failed to read {}: {}", file_path, e)
                    }),
                });
            }
        };
        let patched = apply_unified_diff(&original, patch);
        match fs::write(file_path, &patched) {
            Ok(_) => {
                return Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "applied": true,
                        "file_path": file_path,
                        "original_lines": original.lines().count(),
                        "new_lines": patched.lines().count(),
                        "warning": "BRAINIAK_ALLOW_DIRECT_PATCH was used — direct patching is deprecated"
                    }),
                });
            }
            Err(e) => {
                return Ok(ToolResponse {
                    ok: false,
                    output: serde_json::json!({
                        "error": "write_error",
                        "message": format!("failed to write {}: {}", file_path, e)
                    }),
                });
            }
        }
    }

    Ok(ToolResponse {
        ok: false,
        output: serde_json::json!({
            "error": "staging_required",
            "message": "staging_id required — use preview_patch first"
        }),
    })
}

/// `run_health_checks` – Run language-specific health checks (cargo check, npm typecheck, etc.).
///
/// Supports `staging_id` to run checks against a preview_patch staging tree.
pub fn run_health_checks_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let task_id = get_str_param(request, "task_id")?;
    let staging_id = request.args.get("staging_id").and_then(|v| v.as_str());
    let cwd: String = if let Some(sid) = staging_id {
        staging_dir(sid).to_string_lossy().into_owned()
    } else {
        request
            .args
            .get("cwd")
            .and_then(|v| v.as_str())
            .unwrap_or(".")
            .to_string()
    };
    let mut results = Vec::new();

    // Detect project type and run appropriate health checks
    let has_cargo_toml = Path::new(&cwd).join("Cargo.toml").exists();
    let has_package_json = Path::new(&cwd).join("package.json").exists();
    let _has_pyproject = Path::new(&cwd).join("pyproject.toml").exists()
        || Path::new(&cwd).join("setup.py").exists();
    let _has_go_mod = Path::new(&cwd).join("go.mod").exists();

    if has_cargo_toml {
        let checks = vec![
            ("cargo_check", vec!["check"]),
            ("cargo_test", vec!["test", "--no-run"]),
        ];
        for (name, args) in checks {
            let output = Command::new("cargo").args(&args).current_dir(&cwd).output();
            match output {
                Ok(o) => results.push(serde_json::json!({
                    "check": name,
                    "status": if o.status.success() { "pass" } else { "fail" },
                    "output": format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
                })),
                Err(e) => results.push(serde_json::json!({
                    "check": name,
                    "status": "error",
                    "output": format!("{}: {}", name, e),
                })),
            }
        }
    } else if has_package_json {
        // Detect package manager
        let tool = if Path::new(&cwd).join("pnpm-workspace.yaml").exists()
            || Path::new(&cwd).join("pnpm-lock.yaml").exists()
        {
            "pnpm"
        } else {
            "npm"
        };
        let checks = vec![("typecheck", vec!["typecheck"]), ("lint", vec!["lint"])];
        for (name, args) in checks {
            let output = Command::new(tool).args(&args).current_dir(&cwd).output();
            match output {
                Ok(o) => results.push(serde_json::json!({
                    "check": format!("{}_{}", tool, name),
                    "status": if o.status.success() { "pass" } else { "fail" },
                    "output": format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
                })),
                Err(e) => results.push(serde_json::json!({
                    "check": format!("{}_{}", tool, name),
                    "status": "error",
                    "output": format!("{}: {}", name, e),
                })),
            }
        }
    }

    let all_pass = results.iter().all(|r| r["status"].as_str() == Some("pass"));
    let health_token = if all_pass {
        Some(format!("health-{}", chrono::Utc::now().timestamp()))
    } else {
        None
    };

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "task_id": task_id,
            "checks": results,
            "all_pass": all_pass,
            "health_token": health_token,
            "cwd": cwd,
            "staging_id": staging_id,
        }),
    })
}
