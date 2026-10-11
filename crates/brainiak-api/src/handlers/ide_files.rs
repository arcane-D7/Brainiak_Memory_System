//! ide_files handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Subagents — IDE file browser (VS Code / Cursor / Windsurf agents)
// ---------------------------------------------------------------------------

/// Safe base directories for agent file access.
pub(crate) fn safe_agent_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = vec![];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".agents"));
        dirs.push(
            home.join("AppData")
                .join("Roaming")
                .join("Code - Insiders")
                .join("User")
                .join("prompts"),
        );
        dirs.push(
            home.join("AppData")
                .join("Roaming")
                .join("Code")
                .join("User")
                .join("prompts"),
        );
        dirs.push(
            home.join("AppData")
                .join("Roaming")
                .join("Cursor")
                .join("User")
                .join("prompts"),
        );
        // Linux/macOS paths
        dirs.push(
            home.join(".config")
                .join("Code")
                .join("User")
                .join("prompts"),
        );
        dirs.push(
            home.join(".config")
                .join("Code - Insiders")
                .join("User")
                .join("prompts"),
        );
    }
    dirs
}

pub(crate) fn is_safe_path(path: &std::path::Path) -> bool {
    let safe = safe_agent_dirs();
    // Normalize both sides: clients may send paths with forward slashes,
    // mixed separators, or `\\?\` prefixes; raw `starts_with` misses those.
    // Lexical normalization keeps this cheap (no fs access on the deny path).
    let normalized = normalize_path(path);
    safe.iter()
        .any(|base| normalized.starts_with(normalize_path(base)))
}

/// Lexically normalize a path: forward slashes -> platform separators,
/// resolve `.`/`..`, strip Windows verbatim prefixes. No filesystem calls.
fn normalize_path(path: &std::path::Path) -> std::path::PathBuf {
    let as_str = path
        .to_string_lossy()
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    let as_str = as_str
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| as_str.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or(as_str);
    let p = std::path::PathBuf::from(&as_str);
    let mut out = std::path::PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[derive(serde::Serialize)]
pub(crate) struct IdeAgentFile {
    path: String,
    name: String,
    dir: String,
    size: u64,
    ide: String,
}

pub(crate) fn detect_ide_from_path(path: &str) -> String {
    if path.contains("Code - Insiders") {
        "vscode-insiders".into()
    } else if path.contains("Cursor") {
        "cursor".into()
    } else if path.contains("Windsurf") {
        "windsurf".into()
    } else if path.contains("Code") && !path.contains("Insiders") {
        "vscode".into()
    } else {
        "local".into()
    }
}

pub(crate) async fn list_ide_agent_files() -> ApiResult<Value> {
    let dirs = safe_agent_dirs();
    let mut files: Vec<IdeAgentFile> = vec![];

    for base in &dirs {
        if !base.exists() {
            continue;
        }
        // Walk the directory recursively up to 4 levels deep.
        let walker = walkdir::WalkDir::new(base).max_depth(4);
        for entry in walker.into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                let path = entry.path();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or_default();
                if matches!(ext, "md" | "json" | "yaml" | "yml" | "toml" | "txt") {
                    let path_str = path.to_string_lossy().to_string();
                    let ide = detect_ide_from_path(&path_str);
                    files.push(IdeAgentFile {
                        path: path_str.clone(),
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        dir: path.parent().unwrap_or(path).to_string_lossy().to_string(),
                        size: entry.metadata().map(|m| m.len()).unwrap_or(0),
                        ide,
                    });
                }
            }
        }
    }

    files.sort_by(|a, b| a.ide.cmp(&b.ide).then(a.path.cmp(&b.path)));
    Ok(Json(
        serde_json::json!({ "files": files, "count": files.len() }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct FilePathQuery {
    path: String,
}

pub(crate) async fn read_ide_agent_file(Query(q): Query<FilePathQuery>) -> ApiResult<Value> {
    let path = std::path::PathBuf::from(&q.path);
    if !is_safe_path(&path) {
        return Err(ApiError(anyhow::anyhow!(
            "path not in allowed directories: {}",
            q.path
        )));
    }
    if !path.exists() {
        return Err(ApiError(anyhow::anyhow!("file not found: {}", q.path)));
    }
    let content = std::fs::read_to_string(&path)?;
    Ok(Json(
        serde_json::json!({ "path": q.path, "content": content }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct WriteFileRequest {
    path: String,
    content: String,
}

pub(crate) async fn write_ide_agent_file(Json(req): Json<WriteFileRequest>) -> ApiResult<Value> {
    let path = std::path::PathBuf::from(&req.path);
    if !is_safe_path(&path) {
        return Err(ApiError(anyhow::anyhow!(
            "path not in allowed directories: {}",
            req.path
        )));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &req.content)?;
    Ok(Json(
        serde_json::json!({ "ok": true, "path": req.path, "bytes": req.content.len() }),
    ))
}
