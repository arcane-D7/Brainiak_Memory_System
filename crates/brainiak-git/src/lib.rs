use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::process::Command;

pub fn current_branch(repo_path: &str) -> Result<String> {
    run_git_args(repo_path, &["rev-parse", "--abbrev-ref", "HEAD"])
}

pub fn changed_files(repo_path: &str) -> Result<Vec<String>> {
    let output = run_git_args(repo_path, &["status", "--porcelain"])?;
    let files = output
        .lines()
        .filter_map(|line| line.get(3..).map(str::trim).map(str::to_string))
        .filter(|s| !s.is_empty())
        .collect();
    Ok(files)
}

// ---------------------------------------------------------------------------
// Git log
// ---------------------------------------------------------------------------

/// A single entry from `git log`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitLogEntry {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub message: String,
    pub files: Vec<String>,
}

/// Return up to `max_entries` commit log entries including changed file names.
pub fn git_log(repo_path: &str, max_entries: usize) -> Result<Vec<GitLogEntry>> {
    let limit = format!("-{max_entries}");
    // Output format: each commit starts with a marker line, then file names.
    // Using NUL (\0) as field separator to handle special chars safely.
    let raw = run_git_args(
        repo_path,
        &[
            "log",
            limit.as_str(),
            "--format=COMMIT\x1f%H\x1f%an\x1f%ai\x1f%s",
            "--name-only",
        ],
    )?;

    let mut entries: Vec<GitLogEntry> = Vec::new();
    let mut current: Option<GitLogEntry> = None;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("COMMIT\x1f") {
            // Flush previous entry.
            if let Some(e) = current.take() {
                entries.push(e);
            }
            let parts: Vec<&str> = rest.splitn(4, '\x1f').collect();
            if parts.len() == 4 {
                current = Some(GitLogEntry {
                    hash: parts[0].to_string(),
                    author: parts[1].to_string(),
                    date: parts[2].to_string(),
                    message: parts[3].to_string(),
                    files: Vec::new(),
                });
            }
        } else if !line.trim().is_empty()
            && let Some(e) = current.as_mut()
        {
            e.files.push(line.trim().to_string());
        }
    }
    if let Some(e) = current {
        entries.push(e);
    }
    Ok(entries)
}

/// Return a de-duplicated, ordered list of files changed in recent commits.
pub fn recently_changed_files(repo_path: &str, max_commits: usize) -> Result<Vec<String>> {
    let log = git_log(repo_path, max_commits)?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut result: Vec<String> = Vec::new();
    for entry in log {
        for file in entry.files {
            if seen.insert(file.clone()) {
                result.push(file);
            }
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// Git diff
// ---------------------------------------------------------------------------

/// Return the diff output between two refs (or working tree if None).
/// If `from_ref` is None, diff shows unstaged working-tree changes.
/// If `to_ref` is None, diff shows changes from `from_ref` to working tree.
pub fn git_diff(repo_path: &str, from_ref: Option<&str>, to_ref: Option<&str>) -> Result<String> {
    let mut args: Vec<&str> = vec!["diff"];
    if let Some(from) = from_ref {
        args.push(from);
    }
    if let Some(to) = to_ref {
        args.push(to);
    }
    run_git_args(repo_path, &args)
}

// ---------------------------------------------------------------------------
// Git show
// ---------------------------------------------------------------------------

/// Show the contents or diff of a specific git object (commit, blob, tag).
/// Optionally restricted to a single file `path`.
pub fn git_show(repo_path: &str, ref_: &str, path: Option<&str>) -> Result<String> {
    let mut args: Vec<&str> = vec!["show", ref_];
    if let Some(p) = path {
        args.push("--");
        args.push(p);
    }
    run_git_args(repo_path, &args)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn run_git_args(repo_path: &str, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("--no-pager")
        .args(args)
        .current_dir(repo_path)
        .output()?;
    if !out.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&out.stderr).to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

// ---------------------------------------------------------------------------
// Git Watcher (Bloco H) — observe worktree events
// ---------------------------------------------------------------------------

/// A single file entry in the git status output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub status: String,
}

/// Structured summary of the current git status with proper boolean fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusSummary {
    pub branch: String,
    pub is_dirty: bool,
    pub is_staged: bool,
    pub has_untracked: bool,
    pub has_conflicts: bool,
    pub changed_files: Vec<ChangedFile>,
}

/// Build a `GitStatusSummary` using git2 for proper boolean serialization.
///
/// Uses `git2::Status::intersects()` to derive boolean values, avoiding
/// the string-based serialization that caused `is_dirty` to appear as `""`.
pub fn git_status_summary(repo_path: &str) -> Result<GitStatusSummary> {
    let repo = git2::Repository::open(repo_path)?;
    let branch = match repo.head() {
        Ok(head) => match head.shorthand() {
            Ok(name) => name.to_string(),
            Err(_) => "unknown".to_string(),
        },
        Err(_) => "unknown".to_string(),
    };

    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true);
    opts.recurse_untracked_dirs(true);
    opts.renames_head_to_index(true);
    opts.renames_index_to_workdir(true);

    let statuses = repo.statuses(Some(&mut opts))?;

    let is_dirty = statuses.iter().any(|s| {
        s.status().intersects(
            git2::Status::WT_MODIFIED
                | git2::Status::WT_DELETED
                | git2::Status::WT_RENAMED
                | git2::Status::WT_TYPECHANGE,
        )
    });

    let is_staged = statuses.iter().any(|s| {
        s.status().intersects(
            git2::Status::INDEX_NEW
                | git2::Status::INDEX_MODIFIED
                | git2::Status::INDEX_DELETED
                | git2::Status::INDEX_RENAMED
                | git2::Status::INDEX_TYPECHANGE,
        )
    });

    let has_untracked = statuses
        .iter()
        .any(|s| s.status().intersects(git2::Status::WT_NEW));

    let has_conflicts = statuses
        .iter()
        .any(|s| s.status().intersects(git2::Status::CONFLICTED));

    let changed_files: Vec<ChangedFile> = statuses
        .iter()
        .map(|s| {
            let path = s.path().unwrap_or("unknown").to_string();
            let status = format_status(s.status());
            ChangedFile { path, status }
        })
        .collect();

    Ok(GitStatusSummary {
        branch,
        is_dirty,
        is_staged,
        has_untracked,
        has_conflicts,
        changed_files,
    })
}

fn format_status(status: git2::Status) -> String {
    let mut parts = Vec::new();
    if status.intersects(git2::Status::INDEX_NEW) {
        parts.push("added");
    }
    if status.intersects(git2::Status::INDEX_MODIFIED) {
        parts.push("staged");
    }
    if status.intersects(git2::Status::INDEX_DELETED) {
        parts.push("deleted");
    }
    if status.intersects(git2::Status::INDEX_RENAMED) {
        parts.push("renamed");
    }
    if status.intersects(git2::Status::INDEX_TYPECHANGE) {
        parts.push("typechange");
    }
    if status.intersects(git2::Status::WT_MODIFIED) {
        parts.push("modified");
    }
    if status.intersects(git2::Status::WT_DELETED) {
        parts.push("unstaged-deleted");
    }
    if status.intersects(git2::Status::WT_RENAMED) {
        parts.push("unstaged-renamed");
    }
    if status.intersects(git2::Status::WT_TYPECHANGE) {
        parts.push("unstaged-typechange");
    }
    if status.intersects(git2::Status::WT_NEW) {
        parts.push("untracked");
    }
    if status.intersects(git2::Status::CONFLICTED) {
        parts.push("conflicted");
    }
    if parts.is_empty() {
        parts.push("current");
    }
    parts.join("+")
}

/// Structured summary of the current git state for a repository.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitState {
    pub repo_path: String,
    pub branch: String,
    pub remote_url: Option<String>,
    pub ahead_by: usize,
    pub behind_by: usize,
    pub changed_files: Vec<String>,
    pub recent_commits: Vec<GitLogEntry>,
    pub has_uncommitted_changes: bool,
    pub merge_in_progress: bool,
}

/// Get a comprehensive snapshot of the git state for a repository.
pub fn git_state(repo_path: &str) -> Result<GitState> {
    let branch = current_branch(repo_path).unwrap_or_else(|_| "unknown".to_string());
    let remote_url = run_git_args(repo_path, &["remote", "get-url", "origin"]).ok();
    let changed = changed_files(repo_path).unwrap_or_default();
    let recent = git_log(repo_path, 5).unwrap_or_default();

    let mut ahead_by = 0usize;
    let mut behind_by = 0usize;
    if let Ok(status) = run_git_args(repo_path, &["status", "--porcelain", "-b"])
        && let Some(first_line) = status.lines().next()
        && let Some(bracket) = first_line.find('[')
    {
        let info = &first_line[bracket..];
        for part in info.split(',') {
            let part = part.trim_matches(|c: char| c == '[' || c == ']').trim();
            if let Some(n) = part.strip_prefix("ahead ") {
                ahead_by = n.parse().unwrap_or(0);
            }
            if let Some(n) = part.strip_prefix("behind ") {
                behind_by = n.parse().unwrap_or(0);
            }
        }
    }

    let has_uncommitted = !changed.is_empty();
    let merge_in_progress = std::path::Path::new(repo_path)
        .join(".git")
        .join("MERGE_HEAD")
        .exists();

    Ok(GitState {
        repo_path: repo_path.to_string(),
        branch,
        remote_url,
        ahead_by,
        behind_by,
        changed_files: changed,
        recent_commits: recent,
        has_uncommitted_changes: has_uncommitted,
        merge_in_progress,
    })
}

/// Check if a merge just completed (MERGE_HEAD no longer exists but HEAD moved).
pub fn detect_merge_completed(repo_path: &str, previous_head: &str) -> Option<String> {
    let merge_head_path = std::path::Path::new(repo_path)
        .join(".git")
        .join("MERGE_HEAD");
    if merge_head_path.exists() {
        return None;
    }
    let current_head = run_git_args(repo_path, &["rev-parse", "HEAD"]).ok()?;
    if current_head != previous_head
        && let Ok(parents) = run_git_args(repo_path, &["rev-list", "--parents", "-n", "1", "HEAD"])
    {
        let count = parents.split_whitespace().count();
        if count > 2 {
            return Some(current_head);
        }
    }
    None
}

/// Detect if a push happened by comparing local vs remote tracking branch.
pub fn detect_push(repo_path: &str) -> Result<bool> {
    let branch = current_branch(repo_path)?;
    let local = run_git_args(repo_path, &["rev-parse", &branch])?;
    let remote_ref = format!("origin/{branch}");
    let remote = run_git_args(repo_path, &["rev-parse", &remote_ref]);
    match remote {
        Ok(remote_hash) => Ok(local == remote_hash),
        Err(_) => Ok(false),
    }
}

/// Check if a branch was merged into main by looking at the merge-base.
pub fn is_branch_merged(repo_path: &str, branch: &str, target: &str) -> Result<bool> {
    let merge_base = run_git_args(repo_path, &["merge-base", target, branch])?;
    let branch_tip = run_git_args(repo_path, &["rev-parse", branch])?;
    Ok(merge_base == branch_tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_files_filter_empty_lines() {
        let output = " M src/main.rs\n?? new.txt\n\n D old.rs\n";
        let files: Vec<String> = output
            .lines()
            .filter_map(|line| line.get(3..).map(str::trim).map(str::to_string))
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(files.len(), 3, "should parse 3 non-empty file entries");
        assert_eq!(files[0], "src/main.rs");
    }

    #[test]
    fn current_branch_fails_outside_repo() {
        // This should fail gracefully when not in a git repo
        let result = current_branch("/nonexistent/path/12345");
        assert!(result.is_err(), "should fail for non-existent path");
    }
}
