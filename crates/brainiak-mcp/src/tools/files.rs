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
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Resolve a file path against the workspace root, enforcing security boundaries.
///
/// - Rejects absolute paths
/// - Rejects paths containing `..` (traversal)
/// - Joins the path against workspace_root
/// - Canonicalizes and verifies the result stays within workspace_root
/// - Returns the resolved absolute path
pub fn resolve_file_path(path_str: &str, workspace_root: &Path) -> Result<PathBuf, String> {
    let path = Path::new(path_str);

    // Reject absolute paths
    if path.is_absolute() {
        return Err(format!("absolute paths are not allowed: '{path_str}'"));
    }

    // Reject path traversal
    if path_str.contains("..") {
        return Err(format!(
            "path traversal ('..') is not allowed: '{path_str}'"
        ));
    }

    // Join against workspace root
    let resolved = workspace_root.join(path);

    // Canonicalize workspace root (best-effort) — use dunce to strip \\?\ prefix on Windows
    let canonical_root =
        dunce::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());

    // For existing files, canonicalize normally. For non-existent files,
    // canonicalize the parent directory and rejoin the filename to prevent
    // symlink escape.
    let canonical_resolved = match dunce::canonicalize(&resolved) {
        Ok(canonical) => canonical,
        Err(_) => {
            let parent = resolved
                .parent()
                .ok_or_else(|| "cannot resolve parent directory of the path".to_string())?;
            let canonical_parent = dunce::canonicalize(parent)
                .map_err(|_| format!("parent directory does not exist: '{}'", parent.display()))?;
            let file_name = resolved
                .file_name()
                .ok_or_else(|| "invalid file name in path".to_string())?;
            canonical_parent.join(file_name)
        }
    };

    // Verify the resolved path stays within workspace root
    if !canonical_resolved.starts_with(&canonical_root) {
        return Err(format!("path escapes workspace boundary: '{path_str}'"));
    }

    Ok(canonical_resolved)
}

/// Get the workspace root for file operations.
/// Tries to detect from CWD, falls back to CWD itself.
pub(crate) fn get_workspace_root() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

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

    // Extract files from patch and count additions/deletions. Accept both
    // git-style headers and the shorter ---/+++ unified-diff form.
    for line in patch.lines() {
        if line.starts_with("+++ /dev/null")
            || line.starts_with("deleted file mode")
            || line.starts_with("rename from ")
            || line.starts_with("rename to ")
        {
            is_destructive = true;
        } else if let Some(rest) = line.strip_prefix("diff --git a/") {
            if let Some((_, new_path)) = rest.split_once(" b/") {
                push_patch_file(&mut files_in_patch, new_path);
                protected_paths_affected |= is_protected_patch_path(new_path);
            }
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            if rest != "/dev/null" {
                push_patch_file(&mut files_in_patch, rest);
                protected_paths_affected |= is_protected_patch_path(rest);
            }
        } else if let Some(rest) = line.strip_prefix("--- ") {
            protected_paths_affected |= is_protected_patch_path(rest);
        } else if line.starts_with('+') && !line.starts_with("+++") {
            additions += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            deletions += 1;
        }
    }

    files_in_patch.sort();
    files_in_patch.dedup();

    if !patch.trim().is_empty() && files_in_patch.is_empty() {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "invalid_patch",
                "message": "patch must be a unified diff with file headers",
            }),
        });
    }

    // --- Path traversal prevention ---
    // Validate ALL file paths extracted from the patch before any I/O.
    // This check runs AFTER files_in_patch is populated.
    let workspace_root = get_workspace_root();
    let resolved_files: Vec<PathBuf> = match files_in_patch
        .iter()
        .map(|fname| resolve_file_path(fname, &workspace_root))
        .collect::<Result<Vec<_>, String>>()
    {
        Ok(files) => files,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "path_traversal",
                    "message": format!("blocked path in patch: {e}"),
                }),
            });
        }
    };

    // Generate staging_id — SEC: cryptographically random (timestamp is guessable,
    // letting a local attacker pre-create staging dirs)
    let staging_id = format!("staging-{}", uuid::Uuid::new_v4());
    let staging_path = staging_dir(&request.workspace_id, &staging_id)?;
    fs::create_dir_all(&staging_path)?;

    // Copy original files to staging using resolved paths
    for (file, resolved) in files_in_patch.iter().zip(resolved_files.iter()) {
        let original = fs::read_to_string(resolved).unwrap_or_default();
        let staged = staging_path.join(file);
        if let Some(parent) = staged.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(staging_path.join(file), original)?;
    }

    // Apply patch in staging
    for file in &files_in_patch {
        if let Err(e) = apply_patch_to_staging(&request.workspace_id, &staging_id, file, patch) {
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

    // Suggest health checks based on file extensions found in the patch
    let suggested_health_checks = suggest_health_checks(&files_in_patch);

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
            "suggested_health_checks": suggested_health_checks,
            "line_count": patch.lines().count(),
            "summary": format!("{} file(s) staged, +{} -{} lines{}", files_in_patch.len(), additions, deletions,
                if is_destructive { " [DESTRUCTIVE]" } else { "" }),
        }),
    })
}

/// Suggest health checks based on file extensions in the patch diff.
///
/// Analyzes the file paths from the patch and returns a list of suggested
/// health check commands appropriate for the languages detected.
fn suggest_health_checks(files: &[String]) -> Vec<serde_json::Value> {
    let mut suggestions: Vec<serde_json::Value> = Vec::new();

    for file in files {
        if file.ends_with(".rs") {
            // Only add rust checks once
            if !suggestions.iter().any(|s| s["check"] == "cargo_check") {
                suggestions.push(serde_json::json!({
                    "check": "cargo_check",
                    "command": "cargo check --workspace",
                    "reason": "Rust file modified",
                }));
                suggestions.push(serde_json::json!({
                    "check": "cargo_test",
                    "command": "cargo test --workspace",
                    "reason": "Rust file modified",
                }));
                suggestions.push(serde_json::json!({
                    "check": "cargo_clippy",
                    "command": "cargo clippy --workspace -- -D warnings",
                    "reason": "Rust file modified",
                }));
            }
        } else if file.ends_with(".ts") || file.ends_with(".tsx") || file.ends_with(".js") {
            if !suggestions.iter().any(|s| s["check"] == "tsc") {
                suggestions.push(serde_json::json!({
                    "check": "tsc",
                    "command": "npx tsc --noEmit",
                    "reason": "TypeScript/JavaScript file modified",
                }));
            }
        } else if file.ends_with(".jsx") {
            if !suggestions.iter().any(|s| s["check"] == "vitest") {
                suggestions.push(serde_json::json!({
                    "check": "vitest",
                    "command": "npx vitest run",
                    "reason": "React component modified",
                }));
            }
        } else if file.ends_with(".py") {
            if !suggestions.iter().any(|s| s["check"] == "pytest") {
                suggestions.push(serde_json::json!({
                    "check": "pytest",
                    "command": "python -m pytest",
                    "reason": "Python file modified",
                }));
            }
        } else if file.ends_with(".go") && !suggestions.iter().any(|s| s["check"] == "go_test") {
            suggestions.push(serde_json::json!({
                "check": "go_test",
                "command": "go test ./...",
                "reason": "Go file modified",
            }));
        }
    }

    suggestions
}

fn push_patch_file(files: &mut Vec<String>, raw_path: &str) {
    let path = raw_path
        .split_once('\t')
        .map(|(path, _)| path)
        .unwrap_or(raw_path)
        .trim();
    let path = path.strip_prefix("b/").unwrap_or(path);
    if !path.is_empty() && path != "/dev/null" {
        files.push(path.to_string());
    }
}

fn is_protected_patch_path(raw_path: &str) -> bool {
    let path = raw_path
        .split_once('\t')
        .map(|(path, _)| path)
        .unwrap_or(raw_path)
        .to_lowercase();
    path.contains(".env")
        || path.contains("/.ssh/")
        || path.contains(".key")
        || path.contains(".pem")
        || path.contains("cargo.lock")
        || path.contains("package-lock")
        || path.contains("pnpm-lock")
}

/// `read_file` – Read the contents of a workspace file with optional offset and limit.
pub fn read_file_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    // Resolve path against workspace root
    let workspace_root = get_workspace_root();
    let resolved_path = match resolve_file_path(file_path, &workspace_root) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_path",
                    "message": e,
                }),
            });
        }
    };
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
    let content = match fs::read_to_string(&resolved_path) {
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
            "file_path": resolved_path.to_string_lossy(),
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
    // Resolve path against workspace root
    let workspace_root = get_workspace_root();
    let resolved_path = match resolve_file_path(file_path, &workspace_root) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_path",
                    "message": e,
                }),
            });
        }
    };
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
    if !create_if_missing && !resolved_path.exists() {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "error": "file_not_found",
                "message": format!("file does not exist: {}", file_path)
            }),
        });
    }
    // Create parent directory if needed
    if let Some(parent) = resolved_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::write(&resolved_path, content) {
        Ok(_) => Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "written": true,
                "file_path": resolved_path.to_string_lossy(),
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

/// Normalize a `node_kind` input to its canonical semantic name.
///
/// Accepts both Rust keywords (`fn`, `struct`) and semantic names
/// (`function`, `struct`) for maximum usability.
fn normalize_node_kind(kind: &str) -> String {
    match kind {
        "fn" | "function" => "function".to_string(),
        "struct" => "struct".to_string(),
        "enum" => "enum".to_string(),
        "trait" => "trait".to_string(),
        "impl" => "impl".to_string(),
        "mod" | "module" => "module".to_string(),
        "macro" => "macro".to_string(),
        "const" | "constant" => "constant".to_string(),
        "type" | "type_alias" => "type_alias".to_string(),
        "field" => "field".to_string(),
        other => other.to_string(),
    }
}

/// `apply_patch` – Apply a unified diff patch to a specific file.
///
/// Supports staging_id for validate-before-apply flow and health_token for
/// validation.
pub fn apply_patch_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let patch = get_str_param(request, "patch")?;
    let file_path = get_str_param(request, "file_path")?;
    // Resolve path against workspace root
    let workspace_root = get_workspace_root();
    let resolved_path = match resolve_file_path(file_path, &workspace_root) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_path",
                    "message": e,
                }),
            });
        }
    };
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

    // Health token validation (HMAC-signed)
    let health_token = request.args.get("health_token").and_then(|v| v.as_str());
    if let Some(token) = health_token {
        if let Err(e) = crate::utils::tokens::validate_health_token(token) {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({ "error": format!("invalid health token: {e}") }),
            });
        }
    } else {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({ "error": "health_token is required" }),
        });
    }

    // Staging-based promotion
    let staging_id = request.args.get("staging_id").and_then(|v| v.as_str());
    if let Some(sid) = staging_id {
        let files = vec![file_path.to_string()];
        match promote_staging_to_real(&request.workspace_id, sid, &files) {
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
        let original = match fs::read_to_string(&resolved_path) {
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
        match fs::write(&resolved_path, &patched) {
            Ok(_) => {
                return Ok(ToolResponse {
                    ok: true,
                    output: serde_json::json!({
                        "applied": true,
                        "file_path": resolved_path.to_string_lossy(),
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
        staging_dir(&request.workspace_id, sid)?
            .to_string_lossy()
            .into_owned()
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

    let all_pass =
        !results.is_empty() && results.iter().all(|r| r["status"].as_str() == Some("pass"));
    let health_token = if all_pass {
        Some(crate::utils::tokens::generate_health_token())
    } else {
        None
    };

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "task_id": task_id,
            "checks": results,
            "all_pass": all_pass,
            "checks_run": results.len(),
            "status": if results.is_empty() { "skipped" } else if all_pass { "pass" } else { "fail" },
            "health_token": health_token,
            "cwd": cwd,
            "staging_id": staging_id,
        }),
    })
}

// ---------------------------------------------------------------------------
// AST-aware patching tools
// ---------------------------------------------------------------------------

/// `replace_ast_node` — Replace an AST node identified by kind and name.
///
/// Uses `brainiak_ast` to parse the file, locate the matching node, and
/// replace its source text block with the provided `replacement` string.
pub fn replace_ast_node_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    let raw_node_kind = get_str_param(request, "node_kind")?;
    let node_kind = normalize_node_kind(raw_node_kind);
    let node_name = get_str_param(request, "node_name")?;
    let replacement = get_str_param(request, "replacement")?;

    // Security checks — resolve against workspace root
    let workspace_root = get_workspace_root();
    let resolved_path = match resolve_file_path(file_path, &workspace_root) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_path",
                    "message": e,
                }),
            });
        }
    };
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
                "message": "patching protected paths requires approval"
            }),
        });
    }

    let original = match fs::read_to_string(&resolved_path) {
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

    let ast = match brainiak_ast::parse_file(&resolved_path) {
        Ok(a) => a,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "parse_error",
                    "message": format!("failed to parse {}: {}", file_path, e)
                }),
            });
        }
    };

    // Search recursively for a matching node.
    fn find_node<'a>(
        node: &'a brainiak_ast::AstNode,
        kind: &str,
        name: &str,
    ) -> Option<&'a brainiak_ast::AstNode> {
        let first_line = node.text.lines().next().unwrap_or("");
        if node.kind == kind && first_line.contains(name) {
            return Some(node);
        }
        for child in &node.children {
            if let Some(found) = find_node(child, kind, name) {
                return Some(found);
            }
        }
        None
    }

    let target = match find_node(&ast, &node_kind, node_name) {
        Some(n) => n,
        None => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "node_not_found",
                    "message": format!("no {} named '{}' found in {}", node_kind, node_name, file_path)
                }),
            });
        }
    };

    let patched = match brainiak_ast::replace_node(&original, target, replacement) {
        Ok(s) => s,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "replace_failed",
                    "message": format!("failed to replace node: {}", e)
                }),
            });
        }
    };

    let original_lines = original.lines().count();
    let new_lines = patched.lines().count();
    let diff = new_lines as i64 - original_lines as i64;

    match fs::write(&resolved_path, &patched) {
        Ok(_) => Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "patched": true,
                "file_path": resolved_path.to_string_lossy(),
                "node_kind": node_kind,
                "node_name": node_name,
                "original_lines": original_lines,
                "new_lines": new_lines,
                "line_diff": diff,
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

/// `insert_class_method` — Insert a method into a class or impl block.
///
/// Supported positions: "before_first", "after_first", "end_of_class".
pub fn insert_class_method_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let file_path = get_str_param(request, "file_path")?;
    let class_name = get_str_param(request, "class_name")?;
    let method_code = get_str_param(request, "method_code")?;
    let position = request
        .args
        .get("position")
        .and_then(|v| v.as_str())
        .unwrap_or("end_of_class");

    // Security checks — resolve against workspace root
    let workspace_root = get_workspace_root();
    let resolved_path = match resolve_file_path(file_path, &workspace_root) {
        Ok(p) => p,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "invalid_path",
                    "message": e,
                }),
            });
        }
    };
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
                "message": "patching protected paths requires approval"
            }),
        });
    }

    let original = match fs::read_to_string(&resolved_path) {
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

    let ast = match brainiak_ast::parse_file(&resolved_path) {
        Ok(a) => a,
        Err(e) => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "parse_error",
                    "message": format!("failed to parse {}: {}", file_path, e)
                }),
            });
        }
    };

    // Find the class/impl node.
    fn find_class<'a>(
        node: &'a brainiak_ast::AstNode,
        name: &str,
    ) -> Option<&'a brainiak_ast::AstNode> {
        let first_line = node.text.lines().next().unwrap_or("");
        if (node.kind == "class" || node.kind == "impl") && first_line.contains(name) {
            return Some(node);
        }
        for child in &node.children {
            if let Some(found) = find_class(child, name) {
                return Some(found);
            }
        }
        None
    }

    let class_node = match find_class(&ast, class_name) {
        Some(n) => n,
        None => {
            return Ok(ToolResponse {
                ok: false,
                output: serde_json::json!({
                    "error": "class_not_found",
                    "message": format!("no class or impl named '{}' found in {}", class_name, file_path)
                }),
            });
        }
    };

    let lines: Vec<&str> = original.lines().collect();
    let class_start = class_node.start_line.saturating_sub(1);
    let class_end = class_node
        .end_line
        .saturating_sub(1)
        .min(lines.len().saturating_sub(1));

    // Identify insertion line.
    let insert_line = match position {
        "before_first" => {
            if let Some(first_child) = class_node.children.first() {
                first_child.start_line.saturating_sub(1)
            } else {
                class_start + 1
            }
        }
        "after_first" => {
            if let Some(first_child) = class_node.children.first() {
                first_child.end_line
            } else {
                class_start + 1
            }
        }
        _ => {
            // Insert before the closing brace / last non-empty line
            let mut end = class_end;
            while end > class_start && lines.get(end).is_none_or(|l| l.trim().is_empty()) {
                end -= 1;
            }
            // For brace blocks, insert before the closing brace if dedented.
            if end > class_start {
                let prev_indent = lines[end].chars().take_while(|c| c.is_whitespace()).count();
                let class_indent = lines[class_start]
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .count();
                if prev_indent <= class_indent && lines[end].trim().starts_with("}") {
                    end
                } else {
                    end + 1
                }
            } else {
                class_start + 1
            }
        }
    };

    // Build the new source.
    let mut result = String::new();
    for (idx, line) in lines.iter().enumerate() {
        result.push_str(line);
        result.push('\n');
        if idx + 1 == insert_line {
            result.push_str(method_code);
            if !method_code.ends_with('\n') {
                result.push('\n');
            }
        }
    }

    let original_lines = original.lines().count();
    let new_lines = result.lines().count();
    let diff = new_lines as i64 - original_lines as i64;

    match fs::write(&resolved_path, &result) {
        Ok(_) => Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "patched": true,
                "file_path": resolved_path.to_string_lossy(),
                "class_name": class_name,
                "position": position,
                "insert_line": insert_line + 1,
                "original_lines": original_lines,
                "new_lines": new_lines,
                "line_diff": diff,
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use brainiak_core::ToolRequest;
    use std::sync::Mutex;

    // Shared mutex to prevent parallel CWD changes across tests
    pub(crate) static CWD_LOCK: Mutex<()> = Mutex::new(());

    fn make_request(patch: &str) -> ToolRequest {
        ToolRequest {
            workspace_id: "test".to_string(),
            project_id: None,
            tool: "preview_patch".to_string(),
            args: serde_json::json!({"patch": patch}),
            request_id: "test".to_string(),
        }
    }

    #[test]
    fn test_preview_patch_rejects_path_traversal() {
        let patch =
            "--- a/../../../etc/passwd\n+++ b/../../../etc/passwd\n@@ -1,1 +1,1 @@\n-old\n+new";
        let result = preview_patch_tool(&make_request(patch)).unwrap();
        assert!(!result.ok);
        assert_eq!(result.output["error"], "path_traversal");
    }

    #[test]
    fn test_preview_patch_accepts_valid_paths() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-preview-patch-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::write(
            tmp.join("src/main.rs"),
            "fn main() {\n    println!(\"hello\");\n}\n",
        )
        .unwrap();

        std::env::set_current_dir(&tmp).unwrap();

        let patch = "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,1 +1,2 @@\n fn main() {\n+    println!(\"hello\");\n }";
        let result = preview_patch_tool(&make_request(patch));

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        let result = result.unwrap();
        assert!(result.ok);
        assert!(
            !result.output["files_affected"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn test_preview_patch_counts_additions_deletions() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-preview-patch-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("test.rs"), "line1\nold\nline3\n").unwrap();

        std::env::set_current_dir(&tmp).unwrap();

        let patch =
            "--- a/test.rs\n+++ b/test.rs\n@@ -1,3 +1,4 @@\n line1\n-old\n+new\n+extra\n line3";
        let result = preview_patch_tool(&make_request(patch));

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        let result = result.unwrap();
        assert!(result.ok);
        assert_eq!(result.output["additions"], 2);
        assert_eq!(result.output["deletions"], 1);
    }

    #[test]
    fn test_preview_patch_extracts_git_style_file_and_checks() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-preview-git-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("main.rs"), "fn main() {}\n").unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let patch = "diff --git a/main.rs b/main.rs\n--- a/main.rs\n+++ b/main.rs\n@@ -1 +1 @@\n-fn main() {}\n+fn main() { println!(\"ok\"); }\n";
        let result = preview_patch_tool(&make_request(patch)).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(result.ok);
        assert_eq!(
            result.output["files_affected"],
            serde_json::json!(["main.rs"])
        );
        assert!(
            !result.output["suggested_health_checks"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn test_preview_patch_extracts_added_file() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-preview-add-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let patch = "diff --git a/new.rs b/new.rs\nnew file mode 100644\n--- /dev/null\n+++ b/new.rs\n@@ -0,0 +1 @@\n+fn main() {}\n";
        let result = preview_patch_tool(&make_request(patch)).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(result.ok);
        assert_eq!(
            result.output["files_affected"],
            serde_json::json!(["new.rs"])
        );
        assert_eq!(result.output["additions"], 1);
        assert!(!result.output["is_destructive"].as_bool().unwrap());
    }

    #[test]
    fn test_preview_patch_rejects_editor_patch_format() {
        let request = make_request("*** Begin Patch\n*** Update File: file.rs\n");
        let result = preview_patch_tool(&request).unwrap();
        assert!(!result.ok);
        assert_eq!(result.output["error"], "invalid_patch");
    }

    #[test]
    fn test_preview_patch_marks_delete_and_protected_paths() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-preview-delete-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join(".env"), "SECRET=value\n").unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let patch = "diff --git a/.env b/.env\ndeleted file mode 100644\n--- a/.env\n+++ /dev/null\n@@ -1 +0,0 @@\n-SECRET=value\n";
        let result = preview_patch_tool(&make_request(patch)).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(result.ok);
        assert_eq!(result.output["files_affected"], serde_json::json!([".env"]));
        assert!(result.output["is_destructive"].as_bool().unwrap());
        assert!(result.output["protected_paths_affected"].as_bool().unwrap());
        assert!(result.output["requires_approval"].as_bool().unwrap());
    }

    // ── resolve_file_path tests ────────────────────────────────────────────

    #[test]
    fn test_resolve_file_path_rejects_traversal() {
        let root = PathBuf::from("/tmp/workspace");
        let result = resolve_file_path("../etc/passwd", &root);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains(".."));
    }

    #[test]
    fn test_resolve_file_path_rejects_absolute() {
        let root = std::env::temp_dir();
        // Use a path starting with a drive letter (Windows) or / (Unix)
        let abs = if cfg!(windows) {
            "C:\\Windows\\system32"
        } else {
            "/etc/passwd"
        };
        let result = resolve_file_path(abs, &root);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("absolute"));
    }

    #[test]
    fn test_resolve_file_path_accepts_valid() {
        let tmp =
            std::env::temp_dir().join(format!("brainiak-resolve-valid-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::write(tmp.join("src/main.rs"), "fn main() {}").unwrap();

        let canonical_tmp = dunce::canonicalize(&tmp).unwrap_or_else(|_| tmp.clone());
        let result = resolve_file_path("src/main.rs", &canonical_tmp);
        let path = result.unwrap();
        assert!(path.starts_with(&canonical_tmp));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_resolve_file_path_new_file_in_workspace() {
        let tmp =
            std::env::temp_dir().join(format!("brainiak-resolve-newfile-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let canonical_tmp = dunce::canonicalize(&tmp).unwrap_or_else(|_| tmp.clone());
        let result = resolve_file_path("new_file.txt", &canonical_tmp);
        let path = result.unwrap();
        assert!(path.ends_with("new_file.txt"));
        assert!(path.starts_with(&canonical_tmp));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_resolve_file_path_new_file_in_subdir() {
        let tmp =
            std::env::temp_dir().join(format!("brainiak-resolve-subdir-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("sub")).unwrap();

        let canonical_tmp = dunce::canonicalize(&tmp).unwrap_or_else(|_| tmp.clone());
        let result = resolve_file_path("sub/new_file.rs", &canonical_tmp);
        let path = result.unwrap();
        assert!(path.ends_with("new_file.rs"));
        assert!(path.starts_with(&canonical_tmp));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_resolve_file_path_nonexistent_parent_rejected() {
        let tmp = std::env::temp_dir().join(format!(
            "brainiak-resolve-noparent-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // A file inside a non-existent directory should fail
        let result = resolve_file_path("nonexistent_dir/file.txt", &tmp);
        assert!(result.is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    fn make_request_with_args(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test".to_string(),
        }
    }

    // ── read_file tests ──────────────────────────────────────────────────

    #[test]
    fn test_read_file_valid() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-read-valid-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("test.txt"), "line 1\nline 2\nline 3\n").unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "read_file",
            serde_json::json!({
                "file_path": "test.txt",
            }),
        );
        let result = read_file_tool(&request).unwrap();
        assert!(result.ok);
        assert_eq!(result.output["content"], "line 1\nline 2\nline 3");
        assert_eq!(result.output["total_lines"], 3);

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_read_file_missing_params() {
        let request = make_request_with_args("read_file", serde_json::json!({}));
        let result = read_file_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_read_file_nonexistent() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "brainiak-read-nonexistent-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "read_file",
            serde_json::json!({
                "file_path": "nonexistent.txt",
            }),
        );
        let result = read_file_tool(&request).unwrap();
        assert!(!result.ok);
        // On Windows, the error may be "invalid_path" (path escapes boundary
        // due to short/long path mismatch in canonicalization) or "read_error"
        // (file genuinely does not exist after path resolution succeeds).
        let err = result.output["error"].as_str().unwrap();
        assert!(
            err == "read_error" || err == "invalid_path",
            "expected read_error or invalid_path, got {err}",
        );

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_read_file_with_offset_limit() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-read-offset-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("test.txt"),
            "line 1\nline 2\nline 3\nline 4\nline 5\n",
        )
        .unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "read_file",
            serde_json::json!({
                "file_path": "test.txt",
                "offset": 1,
                "limit": 2,
            }),
        );
        let result = read_file_tool(&request).unwrap();
        assert!(result.ok);
        assert_eq!(result.output["content"], "line 2\nline 3");
        assert_eq!(result.output["lines_read"], 2);
        assert_eq!(result.output["offset"], 1);

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    // ── write_file tests ─────────────────────────────────────────────────

    #[test]
    fn test_write_file_creates_new() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp = std::env::temp_dir().join(format!("brainiak-write-new-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        // Canonicalize the temp dir to avoid short/long path mismatch on Windows
        let canonical_tmp = tmp.canonicalize().unwrap_or_else(|_| tmp.clone());
        std::env::set_current_dir(&canonical_tmp).unwrap();

        let request = make_request_with_args(
            "write_file",
            serde_json::json!({
                "file_path": "new_file.txt",
                "content": "hello world",
            }),
        );
        let result = write_file_tool(&request).unwrap();
        assert!(result.ok, "expected ok, got error: {:?}", result.output);
        assert!(canonical_tmp.join("new_file.txt").exists());
        let content = fs::read_to_string(canonical_tmp.join("new_file.txt")).unwrap();
        assert_eq!(content, "hello world");

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&canonical_tmp);
    }

    #[test]
    fn test_write_file_missing_params() {
        let request = make_request_with_args("write_file", serde_json::json!({}));
        let result = write_file_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_write_file_overwrites_existing() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-write-overwrite-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("existing.txt"), "original content").unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "write_file",
            serde_json::json!({
                "file_path": "existing.txt",
                "content": "updated content",
            }),
        );
        let result = write_file_tool(&request).unwrap();
        assert!(result.ok);
        let content = fs::read_to_string(tmp.join("existing.txt")).unwrap();
        assert_eq!(content, "updated content");

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    // ── apply_patch tests ────────────────────────────────────────────────

    #[test]
    fn test_apply_patch_missing_params() {
        let request = make_request_with_args("apply_patch", serde_json::json!({}));
        let result = apply_patch_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_apply_patch_invalid_token() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-apply-token-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        // Create the target file so path resolution succeeds
        fs::write(tmp.join("test.rs"), "old\n").unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "apply_patch",
            serde_json::json!({
                "patch": "--- a/test.rs\n+++ b/test.rs\n@@ -1 +1 @@\n-old\n+new",
                "file_path": "test.rs",
                "health_token": "bad_token_here",
            }),
        );
        let result = apply_patch_tool(&request).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(!result.ok);
        let err = result.output["error"].as_str().unwrap();
        assert!(
            err.contains("invalid health token"),
            "expected invalid health token, got {err}",
        );
    }

    #[test]
    fn test_apply_patch_requires_token() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-apply-token-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        // Create the target file so path resolution succeeds
        fs::write(tmp.join("test.rs"), "old\n").unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "apply_patch",
            serde_json::json!({
                "patch": "--- a/test.rs\n+++ b/test.rs\n@@ -1 +1 @@\n-old\n+new",
                "file_path": "test.rs",
            }),
        );
        let result = apply_patch_tool(&request).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(!result.ok);
        // The exact error depends on whether path resolution succeeds first.
        // It should be either "health_token is required" or a path error.
        let err = result.output["error"].as_str().unwrap();
        assert!(
            err == "health_token is required" || err == "invalid_path",
            "expected health_token is required or invalid_path, got {err}",
        );
    }

    // ── preview_patch additional tests ───────────────────────────────────

    #[test]
    fn test_preview_patch_missing_patch() {
        let request = make_request_with_args("preview_patch", serde_json::json!({}));
        let result = preview_patch_tool(&request).unwrap();
        // Missing patch defaults to "", resulting in zero files and no changes
        assert!(result.ok);
        assert_eq!(result.output["files_affected"].as_array().unwrap().len(), 0);
        assert_eq!(result.output["additions"], 0);
        assert_eq!(result.output["deletions"], 0);
    }

    #[test]
    fn test_preview_patch_empty_patch() {
        let request = make_request_with_args("preview_patch", serde_json::json!({"patch": ""}));
        let result = preview_patch_tool(&request).unwrap();
        // Empty patch produces zero files and no changes
        assert!(result.ok);
        assert_eq!(result.output["files_affected"].as_array().unwrap().len(), 0);
        assert_eq!(result.output["additions"], 0);
        assert_eq!(result.output["deletions"], 0);
    }

    // ── replace_ast_node tests ───────────────────────────────────────────

    #[test]
    fn test_replace_ast_node_missing_params() {
        let request = make_request_with_args(
            "replace_ast_node",
            serde_json::json!({"file_path": "test.rs"}),
        );
        let result = replace_ast_node_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_replace_ast_node_nonexistent_file() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-ast-nonexistent-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "replace_ast_node",
            serde_json::json!({
                "file_path": "nonexistent.rs",
                "node_kind": "fn",
                "node_name": "main",
                "replacement": "fn replaced() {}",
            }),
        );
        let result = replace_ast_node_tool(&request).unwrap();
        assert!(!result.ok);
        // On Windows, may get "invalid_path" (canonicalization boundary issue)
        // or "read_error" (file genuinely missing after path resolution).
        let err = result.output["error"].as_str().unwrap();
        assert!(
            err == "read_error" || err == "invalid_path",
            "expected read_error or invalid_path, got {err}",
        );

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    // ── insert_class_method tests ────────────────────────────────────────

    #[test]
    fn test_insert_class_method_missing_params() {
        let request = make_request_with_args(
            "insert_class_method",
            serde_json::json!({"file_path": "test.rs"}),
        );
        let result = insert_class_method_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_insert_class_method_nonexistent_file() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "brainiak-insert-nonexistent-{}",
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "insert_class_method",
            serde_json::json!({
                "file_path": "nonexistent.rs",
                "class_name": "MyClass",
                "method_code": "fn new() -> Self { Self {} }",
            }),
        );
        let result = insert_class_method_tool(&request).unwrap();
        assert!(!result.ok);
        // On Windows, may get "invalid_path" (canonicalization boundary issue)
        // or "read_error" (file genuinely missing after path resolution).
        let err = result.output["error"].as_str().unwrap();
        assert!(
            err == "read_error" || err == "invalid_path",
            "expected read_error or invalid_path, got {err}",
        );

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    // ── run_health_checks tests ──────────────────────────────────────────

    #[test]
    fn test_run_health_checks_missing_params() {
        let request = make_request_with_args("run_health_checks", serde_json::json!({}));
        let result = run_health_checks_tool(&request);
        assert!(result.is_err());
    }

    #[test]
    fn test_run_health_checks_generates_token() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-health-token-{}", uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "run_health_checks",
            serde_json::json!({
                "task_id": "test-task",
            }),
        );
        let result = run_health_checks_tool(&request).unwrap();
        assert!(result.ok);
        assert!(!result.output["all_pass"].as_bool().unwrap());
        assert_eq!(result.output["checks_run"], 0);
        assert_eq!(result.output["status"], "skipped");
        assert!(result.output["health_token"].is_null());

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_insert_class_method_rejects_struct_as_method_target() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-insert-struct-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("fixture.rs"),
            "struct Fixture {\n    value: i32,\n}\n\nimpl Fixture {\n    fn existing(&self) -> i32 { self.value }\n}\n",
        )
        .unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "insert_class_method",
            serde_json::json!({
                "file_path": "fixture.rs",
                "class_name": "Fixture",
                "method_code": "    fn added(&self) -> i32 { self.value + 1 }",
                "position": "end_of_class"
            }),
        );
        let result = insert_class_method_tool(&request).unwrap();
        let content = fs::read_to_string(tmp.join("fixture.rs")).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(result.ok);
        assert!(content.contains("impl Fixture {\n    fn existing"));
        assert!(content.contains("fn added(&self)"));
        assert!(!content.contains("value: i32,\n    fn added"));
    }

    #[test]
    fn test_insert_class_method_rejects_struct_without_impl() {
        let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let original_cwd = std::env::current_dir().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("brainiak-insert-no-impl-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("fixture.rs"),
            "struct Fixture {\n    value: i32,\n}\n",
        )
        .unwrap();
        std::env::set_current_dir(&tmp).unwrap();

        let request = make_request_with_args(
            "insert_class_method",
            serde_json::json!({
                "file_path": "fixture.rs",
                "class_name": "Fixture",
                "method_code": "    fn added(&self) -> i32 { self.value + 1 }",
            }),
        );
        let result = insert_class_method_tool(&request).unwrap();

        std::env::set_current_dir(&original_cwd).unwrap();
        let _ = fs::remove_dir_all(&tmp);

        assert!(!result.ok);
        assert_eq!(result.output["error"], "class_not_found");
    }
}
