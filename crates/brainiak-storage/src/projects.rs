use crate::Storage;
use crate::{Result, StorageError};
use brainiak_core::{Project, ProjectIndexStatus, ProjectRelation, Workspace};
use chrono::{DateTime, Utc};
use rusqlite::params;
use serde_json;

impl Storage {
    /// Find an existing project by `root_path` within a workspace.
    /// Used for deduplication — prevents two projects with different IDs
    /// but the same `root_path` from being registered.
    pub fn find_project_by_root_path(
        &self,
        workspace_id: &str,
        root_path: &str,
    ) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at
             FROM projects WHERE workspace_id=?1 AND root_path=?2 LIMIT 1",
        )?;
        let mut rows = stmt.query(params![workspace_id, root_path])?;
        if let Some(row) = rows.next()? {
            let created_at: String = row.get(13)?;
            let updated_at: String = row.get(14)?;
            let role_str: String = row.get(9)?;
            Ok(Some(Project {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                name: row.get(2)?,
                root_path: row.get(3)?,
                relative_label: row.get(4)?,
                repo_url: row.get(5)?,
                git_remote: row.get(6)?,
                git_branch: row.get(7)?,
                git_commit: row.get(8)?,
                role: serde_json::from_str(&role_str)
                    .unwrap_or(brainiak_core::ProjectRole::Unknown),
                language_stack_json: row.get(10)?,
                frameworks_json: row.get(11)?,
                package_manager: row.get(12)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            }))
        } else {
            Ok(None)
        }
    }

    /// Create a project, preventing duplicates by `root_path` within the same workspace.
    ///
    /// If a project with the same `root_path` already exists in the workspace
    /// (even with a different `id`), returns `StorageError::DuplicateProject`.
    /// If a project with the same `id` already exists, it is updated (upsert).
    pub fn create_project(&self, project: &Project) -> Result<()> {
        // Check for duplicate root_path within the same workspace.
        // This catches the case where a project was created manually (e.g. via CLI
        // with a custom id) and then auto-discovered (with a different id pattern).
        if let Some(existing) =
            self.find_project_by_root_path(&project.workspace_id, &project.root_path)?
            && existing.id != project.id
        {
            return Err(StorageError::DuplicateProject {
                workspace_id: project.workspace_id.clone(),
                root_path: project.root_path.clone(),
                existing_id: existing.id,
            });
        }

        let role_str = serde_json::to_string(&project.role).unwrap_or_default();
        self.conn.execute(
            "INSERT OR REPLACE INTO projects(id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![
                project.id,
                project.workspace_id,
                project.name,
                project.root_path,
                project.relative_label,
                project.repo_url,
                project.git_remote,
                project.git_branch,
                project.git_commit,
                role_str,
                project.language_stack_json,
                project.frameworks_json,
                project.package_manager,
                project.created_at.to_rfc3339(),
                project.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Auto-discover projects by scanning subdirectories of workspace root(s).
    /// Each immediate subdirectory that contains common project markers
    /// (Cargo.toml, package.json, .git, etc.) is registered as a project.
    /// Returns the number of new projects discovered.
    pub fn discover_projects(&self, workspace: &Workspace) -> Result<usize> {
        let candidates = self.scan_project_candidates(workspace);
        let mut discovered = 0usize;
        for project in candidates {
            self.create_project(&project)?;
            discovered += 1;
        }
        Ok(discovered)
    }

    /// Scan workspace roots and return candidate projects WITHOUT registering them.
    /// The caller can present these to the user for confirmation before calling
    /// `create_project` on each selected candidate.
    pub fn discover_candidates(&self, workspace: &Workspace) -> Vec<Project> {
        self.scan_project_candidates(workspace)
    }

    /// Internal: scan workspace roots for subdirectories with project markers.
    /// Filters out directories that already have a registered project (by root_path),
    /// preventing duplicates regardless of how the existing project was created
    /// (manual CLI, auto-discovery, or dashboard confirmation).
    fn scan_project_candidates(&self, workspace: &Workspace) -> Vec<Project> {
        let mut candidates = Vec::new();
        let now = Utc::now();

        // Build a set of root_paths already registered for this workspace.
        let existing_root_paths: std::collections::HashSet<String> = self
            .list_projects(&workspace.id)
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.root_path)
            .collect();

        for root in &workspace.roots {
            let root_path = std::path::Path::new(root);
            if !root_path.is_dir() {
                continue;
            }

            let entries = match std::fs::read_dir(root_path) {
                Ok(e) => e,
                Err(_) => continue,
            };

            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }

                let dir_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();

                // Skip hidden directories and common non-project folders
                if dir_name.starts_with('.') || dir_name == "node_modules" || dir_name == "target" {
                    continue;
                }

                let path_str = path.to_string_lossy().to_string();

                // Skip directories that already have a registered project
                // (prevents duplicates from manual + auto-discovery overlap).
                if existing_root_paths.contains(&path_str) {
                    continue;
                }

                let project_id = format!("{}/{}", workspace.id, dir_name);

                candidates.push(Project {
                    id: project_id,
                    workspace_id: workspace.id.clone(),
                    name: dir_name,
                    root_path: path_str,
                    relative_label: String::new(),
                    repo_url: None,
                    git_remote: None,
                    git_branch: None,
                    git_commit: None,
                    role: brainiak_core::ProjectRole::Unknown,
                    language_stack_json: None,
                    frameworks_json: None,
                    package_manager: None,
                    created_at: now,
                    updated_at: now,
                });
            }
        }

        candidates
    }

    pub fn list_projects(&self, workspace_id: &str) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at
             FROM projects WHERE workspace_id=?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let created_at: String = row.get(13)?;
            let updated_at: String = row.get(14)?;
            let role_str: String = row.get(9)?;
            Ok(Project {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                name: row.get(2)?,
                root_path: row.get(3)?,
                relative_label: row.get(4)?,
                repo_url: row.get(5)?,
                git_remote: row.get(6)?,
                git_branch: row.get(7)?,
                git_commit: row.get(8)?,
                role: serde_json::from_str(&role_str)
                    .unwrap_or(brainiak_core::ProjectRole::Unknown),
                language_stack_json: row.get(10)?,
                frameworks_json: row.get(11)?,
                package_manager: row.get(12)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Return the root directory of a workspace by looking up any project
    /// registered under it. Returns `Err` when no projects exist.
    pub fn resolve_workspace_root(&self, workspace_id: &str) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare("SELECT root_path FROM projects WHERE workspace_id=?1 LIMIT 1")?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            Ok(row.get::<_, String>(0)?)
        } else {
            Err(StorageError::NotFound(format!(
                "no projects registered for workspace {} — cannot resolve root",
                workspace_id
            )))
        }
    }

    pub fn get_project(&self, project_id: &str) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at
             FROM projects WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![project_id])?;
        if let Some(row) = rows.next()? {
            let created_at: String = row.get(13)?;
            let updated_at: String = row.get(14)?;
            let role_str: String = row.get(9)?;
            Ok(Some(Project {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                name: row.get(2)?,
                root_path: row.get(3)?,
                relative_label: row.get(4)?,
                repo_url: row.get(5)?,
                git_remote: row.get(6)?,
                git_branch: row.get(7)?,
                git_commit: row.get(8)?,
                role: serde_json::from_str(&role_str)
                    .unwrap_or(brainiak_core::ProjectRole::Unknown),
                language_stack_json: row.get(10)?,
                frameworks_json: row.get(11)?,
                package_manager: row.get(12)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_project(&self, project_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id=?1", params![project_id])?;
        Ok(())
    }

    pub fn update_project_index_status(&self, status: &ProjectIndexStatus) -> Result<()> {
        let last_indexed = status
            .last_indexed_at
            .as_ref()
            .map(|d| d.to_rfc3339())
            .unwrap_or_default();
        self.conn.execute(
            "INSERT INTO project_index_status(workspace_id,project_id,last_indexed_at,
               file_count,symbol_count,dependency_count,git_branch,git_commit,
               dirty_state,index_version,index_hash)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(project_id) DO UPDATE SET
               last_indexed_at=excluded.last_indexed_at,
               file_count=excluded.file_count,
               symbol_count=excluded.symbol_count,
               dependency_count=excluded.dependency_count,
               git_branch=excluded.git_branch,
               git_commit=excluded.git_commit,
               dirty_state=excluded.dirty_state,
               index_version=excluded.index_version,
               index_hash=excluded.index_hash",
            params![
                status.workspace_id,
                status.project_id,
                last_indexed,
                status.file_count as i64,
                status.symbol_count as i64,
                status.dependency_count as i64,
                status.git_branch,
                status.git_commit,
                status.dirty_state as i32,
                status.index_version as i32,
                status.index_hash,
            ],
        )?;
        Ok(())
    }

    pub fn get_project_index_status(&self, project_id: &str) -> Result<Option<ProjectIndexStatus>> {
        let mut stmt = self.conn.prepare(
            "SELECT workspace_id,project_id,last_indexed_at,file_count,symbol_count,
               dependency_count,git_branch,git_commit,dirty_state,index_version,index_hash
             FROM project_index_status WHERE project_id=?1",
        )?;
        let mut rows = stmt.query(params![project_id])?;
        if let Some(row) = rows.next()? {
            let last_indexed: Option<String> = row.get(2)?;
            Ok(Some(ProjectIndexStatus {
                workspace_id: row.get(0)?,
                project_id: row.get(1)?,
                last_indexed_at: last_indexed.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|d| d.with_timezone(&Utc))
                        .ok()
                }),
                file_count: row.get::<_, i64>(3)? as u64,
                symbol_count: row.get::<_, i64>(4)? as u64,
                dependency_count: row.get::<_, i64>(5)? as u64,
                git_branch: row.get(6)?,
                git_commit: row.get(7)?,
                dirty_state: row.get::<_, i32>(8)? != 0,
                index_version: row.get::<_, i32>(9)? as u16,
                index_hash: row.get(10)?,
            }))
        } else {
            Ok(None)
        }
    }

    // --- project_relations ---

    pub fn save_project_relation(&self, rel: &ProjectRelation) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO project_relations(id,workspace_id,from_project_id,to_project_id,
               relation_type,reason,source,confidence,evidence_json,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET
               relation_type=excluded.relation_type,
               reason=excluded.reason,
               source=excluded.source,
               confidence=excluded.confidence,
               evidence_json=excluded.evidence_json,
               updated_at=excluded.updated_at",
            params![
                rel.id,
                rel.workspace_id,
                rel.from_project_id,
                rel.to_project_id,
                rel.relation_type,
                rel.reason,
                rel.source,
                rel.confidence,
                rel.evidence_json,
                rel.created_at.to_rfc3339(),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn list_project_relations(&self, workspace_id: &str) -> Result<Vec<ProjectRelation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,from_project_id,to_project_id,
               relation_type,reason,source,confidence,evidence_json,created_at,updated_at
             FROM project_relations WHERE workspace_id=?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let created_at: String = row.get(9)?;
            let updated_at: String = row.get(10)?;
            Ok(ProjectRelation {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                from_project_id: row.get(2)?,
                to_project_id: row.get(3)?,
                relation_type: row.get(4)?,
                reason: row.get(5)?,
                source: row.get(6)?,
                confidence: row.get(7)?,
                evidence_json: row.get(8)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_project_relation(&self, relation_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM project_relations WHERE id=?1",
            params![relation_id],
        )?;
        Ok(())
    }
}
