use anyhow::{Context, Result, anyhow, bail};
use brainiak_sandbox::{CustomTask, TaskResult, run_task_with_custom};
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const CONFIG_ENV: &str = "BRAINIAK_SANDBOX_CONFIG";

#[derive(Debug, Parser)]
#[command(
    name = "brainiak-sandbox",
    version,
    about = "Run policy-approved Brainiak sandbox tasks"
)]
struct Cli {
    /// JSON policy/configuration file. If omitted, BRAINIAK_SANDBOX_CONFIG is required.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Verify that the sandbox policy is present and valid.
    Health,
    /// Run one policy-approved task and emit its TaskResult as JSON.
    Run(RunArgs),
}

#[derive(Debug, Args)]
struct RunArgs {
    #[arg(long)]
    task: String,
    /// The working directory must be supplied explicitly and already exist.
    #[arg(long)]
    cwd: PathBuf,
    /// JSON object passed to the sandbox task.
    #[arg(long, default_value = "{}")]
    args: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct SandboxPolicy {
    /// Tasks that this binary is permitted to invoke.
    #[serde(default)]
    allowed_tasks: Vec<String>,
    /// Optional custom task definitions consumed by brainiak-sandbox.
    #[serde(default)]
    custom_tasks: Vec<CustomTask>,
}

fn main() {
    if let Err(error) = execute(Cli::parse()) {
        eprintln!("brainiak-sandbox: {error:#}");
        std::process::exit(1);
    }
}

fn execute(cli: Cli) -> Result<()> {
    let policy = load_policy(cli.config.as_deref())?;
    match cli.command {
        Command::Health => {
            let result = serde_json::json!({
                "status": "healthy",
                "summary": "sandbox policy loaded",
                "allowed_tasks": policy.allowed_tasks.len(),
                "custom_tasks": policy.custom_tasks.len(),
            });
            println!("{}", serde_json::to_string(&result)?);
        }
        Command::Run(run) => {
            validate_cwd(&run.cwd)?;
            if !policy.allowed_tasks.iter().any(|task| task == &run.task) {
                bail!("task '{}' is not allowed by the sandbox policy", run.task);
            }
            let args: Value =
                serde_json::from_str(&run.args).context("--args must be valid JSON")?;
            if !args.is_object() {
                bail!("--args must be a JSON object");
            }
            let task_result = run_task_with_custom(
                &run.task,
                &args,
                &run.cwd.to_string_lossy(),
                &policy.custom_tasks,
            )?;
            emit_task_result(&task_result)?;
        }
    }
    Ok(())
}

fn load_policy(path: Option<&Path>) -> Result<SandboxPolicy> {
    let path = path
        .map(PathBuf::from)
        .or_else(|| std::env::var_os(CONFIG_ENV).map(PathBuf::from));
    let path = path.as_deref().ok_or_else(|| {
        anyhow!("sandbox policy/configuration is required; pass --config or set {CONFIG_ENV}")
    })?;
    let contents = fs::read_to_string(path)
        .with_context(|| format!("failed to read sandbox policy '{}'", path.display()))?;
    let policy: SandboxPolicy = serde_json::from_str(&contents).with_context(|| {
        format!(
            "failed to parse sandbox policy '{}'; expected JSON",
            path.display()
        )
    })?;
    if policy.allowed_tasks.is_empty() {
        bail!("sandbox policy contains no allowed_tasks; refusing to run fail-closed");
    }
    Ok(policy)
}

fn validate_cwd(cwd: &Path) -> Result<()> {
    if !cwd.exists() {
        bail!(
            "--cwd must point to an existing directory: {}",
            cwd.display()
        );
    }
    if !cwd.is_dir() {
        bail!("--cwd must point to a directory: {}", cwd.display());
    }
    Ok(())
}

fn emit_task_result(result: &TaskResult) -> Result<()> {
    println!("{}", serde_json::to_string(result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn parses_run_arguments() {
        let cli = Cli::try_parse_from([
            "brainiak-sandbox",
            "--config",
            "policy.json",
            "run",
            "--task",
            "git_status",
            "--cwd",
            ".",
            "--args",
            "{}",
        ])
        .expect("run arguments should parse");
        assert!(matches!(cli.command, Command::Run(_)));
    }

    #[test]
    fn missing_policy_fails_closed() {
        let error = load_policy(None).expect_err("missing policy must be rejected");
        assert!(
            error
                .to_string()
                .contains("policy/configuration is required")
        );
    }

    #[test]
    fn empty_policy_fails_closed() {
        let mut file = NamedTempFile::new().expect("temporary policy");
        write!(file, "{{\"allowed_tasks\":[]}}").expect("write policy");
        let error = load_policy(Some(file.path())).expect_err("empty policy must be rejected");
        assert!(error.to_string().contains("no allowed_tasks"));
    }
}
