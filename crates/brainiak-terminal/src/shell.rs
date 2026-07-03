//! Interactive shell mode.
//!
//! Provides a REPL with built-in commands:
//! - :help — Show help
//! - :list — List terminal sessions
//! - :output <id> — Show output from a session
//! - :stop <id> — Stop a session
//! - :cd <path> — Change working directory
//! - :exit — Exit the shell

use crate::manager;
use crate::native;
use crate::runner;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

/// Run the interactive shell.
pub fn run_shell(cwd: Option<&str>) -> anyhow::Result<()> {
    let mut current_dir = match cwd {
        Some(c) => PathBuf::from(c),
        None => std::env::current_dir()?,
    };

    let shell_name = native::shell_name();

    println!(
        "brainiak-terminal interactive shell (native: {})",
        shell_name
    );
    println!("Type :help for commands, :exit to quit.");
    println!();

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    loop {
        // Show prompt with current directory
        let prompt = format!("brainiak:{}> ", current_dir.display());
        print!("{}", prompt);
        stdout.flush()?;

        // Read a line
        let mut line = String::new();
        if stdin.lock().read_line(&mut line)? == 0 {
            // EOF (Ctrl+D)
            println!();
            break;
        }

        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        // Check for built-in commands
        if line.starts_with(':') {
            if let Err(e) = handle_builtin_command(line, &mut current_dir) {
                eprintln!("Error: {}", e);
            }
            continue;
        }

        // Execute as a shell command
        match runner::run(line, Some(current_dir.to_str().unwrap_or(".")), 0, false) {
            Ok(result) => {
                if !result.stdout.is_empty() {
                    print!("{}", result.stdout);
                    if !result.stdout.ends_with('\n') {
                        println!();
                    }
                }
                if !result.stderr.is_empty() {
                    eprint!("{}", result.stderr);
                    if !result.stderr.ends_with('\n') {
                        eprintln!();
                    }
                }
                if let Some(code) = result.exit_code
                    && code != 0
                {
                    eprintln!("(exit code: {})", code);
                }

                // Clean up log file
                let _ = std::fs::remove_file(&result.log_path);
            }
            Err(e) => {
                eprintln!("Error: {}", e);
            }
        }
    }

    Ok(())
}

/// Handle a built-in command (starts with ':').
fn handle_builtin_command(line: &str, current_dir: &mut PathBuf) -> anyhow::Result<()> {
    let parts: Vec<&str> = line.splitn(2, ' ').collect();
    let cmd = parts[0];
    let arg = parts.get(1).map(|s| s.trim()).unwrap_or("");

    match cmd {
        ":help" => {
            println!("Built-in commands:");
            println!("  :help              Show this help");
            println!("  :list              List terminal sessions");
            println!("  :output <id>       Show output from a session");
            println!("  :stop <id>          Stop a session");
            println!("  :cd <path>          Change working directory");
            println!("  :exit               Exit the shell");
            println!();
            println!("Any other input is executed as a shell command.");
        }
        ":list" => {
            let sessions = manager::list_sessions(false)?;
            if sessions.is_empty() {
                println!("No terminal sessions found.");
            } else {
                println!("{:<20} {:<8} {:<8}", "SESSION ID", "RUNNING", "EXIT");
                println!("{}", "-".repeat(40));
                for s in &sessions {
                    println!(
                        "{:<20} {:<8} {:<8}",
                        s.session_id,
                        if s.running { "yes" } else { "no" },
                        s.exit_code.map(|c| c.to_string()).unwrap_or("-".into()),
                    );
                }
            }
        }
        ":output" => {
            if arg.is_empty() {
                println!("Usage: :output <session-id>");
                return Ok(());
            }

            match crate::output::read_output(arg, 100, None, "all", None) {
                Ok(result) => {
                    for line in &result.lines {
                        println!("[{}] {} | {}", line.timestamp, line.stream, line.content);
                    }
                    if result.completed {
                        println!("--- Completed ---");
                    }
                }
                Err(e) => {
                    eprintln!("Error reading output: {}", e);
                }
            }
        }
        ":stop" => {
            if arg.is_empty() {
                println!("Usage: :stop <session-id>");
                return Ok(());
            }

            match manager::stop_session(arg, "SIGTERM") {
                Ok(true) => println!("Session {} stopped.", arg),
                Ok(false) => println!("Session {} was already stopped.", arg),
                Err(e) => eprintln!("Error stopping session: {}", e),
            }
        }
        ":cd" => {
            if arg.is_empty() {
                println!("Current directory: {}", current_dir.display());
                return Ok(());
            }

            let new_dir = current_dir.join(arg);
            let new_dir = if new_dir.is_absolute() {
                PathBuf::from(arg)
            } else {
                new_dir
            };

            if new_dir.exists() {
                *current_dir = new_dir.canonicalize().unwrap_or(new_dir);
                println!("Changed to: {}", current_dir.display());
            } else {
                eprintln!("Directory not found: {}", new_dir.display());
            }
        }
        ":exit" | ":quit" => {
            std::process::exit(0);
        }
        _ => {
            println!(
                "Unknown command: {}. Type :help for available commands.",
                cmd
            );
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_handle_builtin_help() {
        // :help should not error
        let mut dir = std::env::temp_dir();
        handle_builtin_command(":help", &mut dir).unwrap();
    }

    #[test]
    fn test_handle_builtin_cd_nonexistent() {
        let mut dir = std::env::temp_dir();
        // Should not error, just print error message
        handle_builtin_command(":cd /nonexistent/path/12345", &mut dir).unwrap();
        // Directory should not have changed
        assert_eq!(dir, std::env::temp_dir());
    }

    #[test]
    fn test_handle_builtin_unknown() {
        let mut dir = std::env::temp_dir();
        // Should not error, just print unknown command
        handle_builtin_command(":unknown", &mut dir).unwrap();
    }

    #[test]
    fn test_handle_builtin_cd_valid() {
        let mut dir = std::env::temp_dir();
        let test_dir = std::env::temp_dir();
        let cmd = format!(":cd {}", test_dir.display());
        handle_builtin_command(&cmd, &mut dir).unwrap();
        // Directory should have changed
        assert!(dir.exists());
    }
}
