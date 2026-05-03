use anyhow::{Result, anyhow};
use std::process::Command;

pub fn current_branch(repo_path: &str) -> Result<String> {
    run_git(repo_path, ["rev-parse", "--abbrev-ref", "HEAD"])
}

pub fn changed_files(repo_path: &str) -> Result<Vec<String>> {
    let output = run_git(repo_path, ["status", "--porcelain"])?;
    let files = output
        .lines()
        .filter_map(|line| line.get(3..).map(str::trim).map(str::to_string))
        .filter(|s| !s.is_empty())
        .collect();
    Ok(files)
}

fn run_git<const N: usize>(repo_path: &str, args: [&str; N]) -> Result<String> {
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
