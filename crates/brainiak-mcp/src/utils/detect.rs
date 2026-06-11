use anyhow::Result;
use brainiak_policy::WorkspacePolicy;

#[allow(dead_code)]
pub fn detect_workspace_from_cwd_explicit(
    base_dir: &str,
    explicit_cwd: Option<&str>,
) -> Option<String> {
    let cwd_str: String = if let Some(c) = explicit_cwd {
        c.to_string()
    } else {
        std::env::current_dir().ok()?.to_string_lossy().to_string()
    };

    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy()).ok()?;
    let workspaces = storage.list_workspaces().ok()?;

    for ws in workspaces {
        for root in &ws.roots {
            let root_norm = root.replace('\\', "/");
            let cwd_norm = cwd_str.replace('\\', "/");
            if cwd_norm.starts_with(&root_norm) {
                eprintln!(
                    "brainiak-mcp: detected workspace_id={} from CWD={cwd_norm}",
                    ws.id
                );
                return Some(ws.id);
            }
        }
    }
    None
}

#[allow(dead_code)]
pub fn detect_workspace_from_cwd(base_dir: &str) -> Option<String> {
    detect_workspace_from_cwd_explicit(base_dir, None)
}

#[allow(dead_code)]
pub fn detect_project_from_cwd(
    base_dir: &str,
    workspace_id: &str,
    explicit_cwd: Option<&str>,
) -> Option<String> {
    let cwd_str = if let Some(c) = explicit_cwd {
        c.replace('\\', "/")
    } else {
        std::env::current_dir()
            .ok()?
            .to_string_lossy()
            .replace('\\', "/")
    };

    let db_path = std::path::Path::new(base_dir).join("auth.db");
    let storage = brainiak_storage::Storage::open(&db_path.to_string_lossy()).ok()?;
    let projects = storage.list_projects(workspace_id).ok()?;

    for proj in &projects {
        let root_norm = proj.root_path.replace('\\', "/");
        if cwd_str.starts_with(&root_norm) {
            eprintln!("brainiak-mcp: detected project_id={} from CWD", proj.id);
            return Some(proj.id.clone());
        }
    }
    None
}

pub fn load_workspace_policy_from_storage(db_path: &str, workspace_id: &str) -> WorkspacePolicy {
    (|| -> Result<WorkspacePolicy> {
        let storage = brainiak_storage::Storage::open(db_path)?;
        if let Some(json) = storage.load_workspace_policy(workspace_id)? {
            Ok(serde_json::from_str(&json)?)
        } else {
            Ok(WorkspacePolicy::default())
        }
    })()
    .unwrap_or_else(|_| WorkspacePolicy::default())
}

pub fn make_display_paths(
    db_path: &str,
    project_id: Option<&str>,
    files: &[String],
) -> Vec<String> {
    let storage = match brainiak_storage::Storage::open(db_path) {
        Ok(s) => s,
        Err(_) => return files.to_vec(),
    };
    let pid = match project_id {
        Some(p) => p.to_string(),
        None => return files.to_vec(),
    };
    let project = match storage.get_project(&pid) {
        Ok(Some(p)) => p,
        _ => return files.to_vec(),
    };
    let root = &project.root_path;
    files
        .iter()
        .map(|f| {
            let normalized = f.replace('\\', "/");
            let root_normalized = root.replace('\\', "/");
            let rel = normalized
                .strip_prefix(&root_normalized)
                .and_then(|r| r.strip_prefix('/'))
                .unwrap_or(&normalized);
            format!("{}:{}", pid, rel)
        })
        .collect()
}

pub fn project_root_prefix(db_path: &str, project_id: &str) -> Option<String> {
    let storage = brainiak_storage::Storage::open(db_path).ok()?;
    let project = storage.get_project(project_id).ok()??;
    Some(project.root_path)
}
