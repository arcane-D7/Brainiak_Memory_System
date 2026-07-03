//! Native shell detection.
#![allow(dead_code)]
//!
//! Detects the appropriate shell to use:
//! 1. BRAINIAK_SHELL environment variable (highest priority)
//! 2. SHELL environment variable (Unix)
//! 3. pwsh (Windows, preferred)
//! 4. powershell (Windows, fallback)
//! 5. cmd (Windows, last resort)
//! 6. /bin/sh (Unix, fallback)

use std::path::PathBuf;

/// Detect the native shell to use.
pub fn detect_shell() -> PathBuf {
    // 1. BRAINIAK_SHELL env var
    if let Ok(shell) = std::env::var("BRAINIAK_SHELL") {
        let path = PathBuf::from(&shell);
        if path.exists() || which(&shell).is_some() {
            return path;
        }
    }

    // 2. SHELL env var (Unix)
    #[cfg(unix)]
    if let Ok(shell) = std::env::var("SHELL") {
        if !shell.is_empty() {
            return PathBuf::from(shell);
        }
    }

    // 3-5. Windows shells
    #[cfg(windows)]
    {
        for shell in &["pwsh", "powershell", "cmd"] {
            if which(shell).is_some() {
                return PathBuf::from(shell);
            }
        }
    }

    // 6. Unix fallback
    #[cfg(unix)]
    {
        PathBuf::from("/bin/sh")
    }

    #[cfg(not(unix))]
    {
        PathBuf::from("cmd")
    }
}

/// Simple `which` implementation — checks if a command exists in PATH.
fn which(cmd: &str) -> Option<PathBuf> {
    let path_env = std::env::var("PATH").ok()?;
    let separator = if cfg!(windows) { ';' } else { ':' };
    let extension = if cfg!(windows) { ".exe" } else { "" };

    for dir in path_env.split(separator) {
        let full_path = std::path::Path::new(dir).join(format!("{}{}", cmd, extension));
        if full_path.exists() {
            return Some(full_path);
        }
    }
    None
}

/// Get the shell name (for display purposes).
pub fn shell_name() -> String {
    detect_shell()
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_shell_returns_something() {
        let shell = detect_shell();
        assert!(!shell.as_os_str().is_empty());
    }

    #[test]
    fn test_shell_name_is_nonempty() {
        let name = shell_name();
        assert!(!name.is_empty());
    }

    #[test]
    fn test_brainiak_shell_env_overrides() {
        let current = detect_shell();
        let current_str = current.to_str().unwrap();
        // Set BRAINIAK_SHELL to the currently detected shell
        unsafe {
            std::env::set_var("BRAINIAK_SHELL", current_str);
        }
        let shell = detect_shell();
        assert_eq!(shell, current);
        unsafe {
            std::env::remove_var("BRAINIAK_SHELL");
        }
    }
}
