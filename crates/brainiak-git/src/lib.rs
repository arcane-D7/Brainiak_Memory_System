use anyhow::{anyhow, Result};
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
pub fn git_diff(
    repo_path: &str,
    from_ref: Option<&str>,
    to_ref: Option<&str>,
) -> Result<String> {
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
