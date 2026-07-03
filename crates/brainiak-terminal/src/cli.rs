//! CLI argument parsing for brainiak-terminal.

use clap::{Parser, Subcommand};

/// brainiak-terminal — A standalone terminal wrapper binary.
#[derive(Parser, Debug)]
#[command(name = "brainiak-terminal", version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Run a command in the native shell
    Run {
        /// The command to execute
        command: String,

        /// Working directory for the command
        #[arg(long)]
        cwd: Option<String>,

        /// Timeout in seconds (0 = no timeout)
        #[arg(long, default_value = "0")]
        timeout: u64,

        /// Run in background (returns session ID immediately)
        #[arg(long)]
        background: bool,

        /// Output format (text or json)
        #[arg(long, default_value = "text")]
        format: String,
    },

    /// Get output from a terminal session
    Output {
        /// Session ID
        id: String,

        /// Number of lines to show (0 = all)
        #[arg(long, default_value = "100")]
        lines: usize,

        /// Filter output by text (grep)
        #[arg(long)]
        filter: Option<String>,

        /// Filter by stream (stdout, stderr, all)
        #[arg(long, default_value = "all")]
        stream: String,

        /// Show output since this ISO timestamp
        #[arg(long)]
        since: Option<String>,

        /// Output format (text or json)
        #[arg(long, default_value = "text")]
        format: String,
    },

    /// List all terminal sessions
    List {
        /// Show only running sessions
        #[arg(long)]
        running_only: bool,

        /// Output format (text or json)
        #[arg(long, default_value = "text")]
        format: String,
    },

    /// Stop a terminal session
    Stop {
        /// Session ID
        id: String,

        /// Signal to send (SIGTERM, SIGKILL)
        #[arg(long, default_value = "SIGTERM")]
        signal: String,
    },

    /// Start an interactive shell session
    Shell {
        /// Working directory
        #[arg(long)]
        cwd: Option<String>,
    },
}

impl Cli {
    pub fn execute(&self) -> anyhow::Result<()> {
        match &self.command {
            Commands::Run {
                command,
                cwd,
                timeout,
                background,
                format,
            } => {
                let result = crate::runner::run(command, cwd.as_deref(), *timeout, *background)?;

                if format == "json" {
                    println!("{}", serde_json::to_string_pretty(&result)?);
                } else {
                    println!("Session: {}", result.session_id);
                    if !result.stdout.is_empty() {
                        println!("--- stdout ---");
                        println!("{}", result.stdout);
                    }
                    if !result.stderr.is_empty() {
                        println!("--- stderr ---");
                        println!("{}", result.stderr);
                    }
                    if let Some(code) = result.exit_code {
                        println!("Exit code: {}", code);
                    }
                    if result.timed_out {
                        println!("TIMED OUT");
                    }
                    println!("Log: {}", result.log_path);
                }
                Ok(())
            }
            Commands::Output {
                id,
                lines,
                filter,
                stream,
                since,
                format,
            } => {
                let result = crate::output::read_output(
                    id,
                    *lines,
                    filter.as_deref(),
                    stream,
                    since.as_deref(),
                )?;

                if format == "json" {
                    println!("{}", serde_json::to_string_pretty(&result)?);
                } else {
                    for line in &result.lines {
                        println!("[{}] {} | {}", line.timestamp, line.stream, line.content);
                    }
                    if result.completed {
                        if let Some(code) = result.exit_code {
                            println!("--- Completed (exit code: {}) ---", code);
                        } else {
                            println!("--- Completed ---");
                        }
                    }
                }
                Ok(())
            }
            Commands::List {
                running_only,
                format,
            } => {
                let sessions = crate::manager::list_sessions(*running_only)?;

                if format == "json" {
                    println!("{}", serde_json::to_string_pretty(&sessions)?);
                } else {
                    if sessions.is_empty() {
                        println!("No terminal sessions found.");
                    } else {
                        println!(
                            "{:<20} {:<8} {:<8} {:<10} CREATED",
                            "SESSION ID", "PID", "RUNNING", "EXIT"
                        );
                        println!("{}", "-".repeat(70));
                        for s in &sessions {
                            println!(
                                "{:<20} {:<8} {:<8} {:<10} {}",
                                s.session_id,
                                s.pid.map(|p| p.to_string()).unwrap_or("-".into()),
                                if s.running { "yes" } else { "no" },
                                s.exit_code.map(|c| c.to_string()).unwrap_or("-".into()),
                                s.created_at.as_deref().unwrap_or("-"),
                            );
                        }
                    }
                }
                Ok(())
            }
            Commands::Stop { id, signal } => {
                match crate::manager::stop_session(id, signal) {
                    Ok(true) => {
                        println!("Session {} stopped (signal: {})", id, signal);
                    }
                    Ok(false) => {
                        println!("Session {} was already stopped", id);
                    }
                    Err(e) => {
                        anyhow::bail!("Failed to stop session {}: {}", id, e);
                    }
                }
                Ok(())
            }
            Commands::Shell { cwd } => {
                crate::shell::run_shell(cwd.as_deref())?;
                Ok(())
            }
        }
    }
}
