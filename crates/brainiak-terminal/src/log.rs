//! Mirror log files for terminal sessions.
//!
//! Each terminal session writes to a log file at:
//! - Unix: /tmp/brainiak-terminals/{id}.log
//! - Windows: %TEMP%/brainiak-terminals/{id}.log
//!
//! Format: `[ISO timestamp] STREAM | content`
//! Where STREAM is "stdout" or "stderr"

use chrono::Utc;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

/// The stream type for a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

impl Stream {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        }
    }
}

/// A mirror log writer for a terminal session.
pub struct MirrorLog {
    writer: BufWriter<File>,
    path: PathBuf,
}

impl MirrorLog {
    /// Create a new mirror log for the given session ID.
    pub fn new(session_id: &str) -> std::io::Result<Self> {
        let dir = log_dir();
        std::fs::create_dir_all(&dir)?;

        #[cfg(unix)]
        {
            let perms = std::fs::Permissions::from_mode(0o700);
            let _ = std::fs::set_permissions(&dir, perms);
        }

        let path = dir.join(format!("{}.log", session_id));
        let file = OpenOptions::new().create(true).append(true).open(&path)?;

        #[cfg(unix)]
        {
            let perms = std::fs::Permissions::from_mode(0o600);
            let _ = std::fs::set_permissions(&path, perms);
        }

        Ok(Self {
            writer: BufWriter::new(file),
            path,
        })
    }

    /// Write a line to the mirror log.
    pub fn write_line(&mut self, stream: Stream, content: &str) -> std::io::Result<()> {
        let timestamp = Utc::now().to_rfc3339();
        writeln!(
            self.writer,
            "[{}] {} | {}",
            timestamp,
            stream.as_str(),
            content
        )?;
        self.writer.flush()?;
        Ok(())
    }

    /// Write a marker line (e.g., "SESSION STARTED", "SESSION STOPPED").
    pub fn write_marker(&mut self, marker: &str) -> std::io::Result<()> {
        let timestamp = Utc::now().to_rfc3339();
        writeln!(self.writer, "[{}] MARKER | {}", timestamp, marker)?;
        self.writer.flush()?;
        Ok(())
    }

    /// Get the path to the log file.
    pub fn path(&self) -> &PathBuf {
        &self.path
    }
}

/// Get the directory where terminal logs are stored.
pub fn log_dir() -> PathBuf {
    std::env::temp_dir().join("brainiak-terminals")
}

/// Get the log file path for a session ID.
pub fn log_path(session_id: &str) -> PathBuf {
    log_dir().join(format!("{}.log", session_id))
}

/// Get the PID file path for a session ID.
pub fn pid_path(session_id: &str) -> PathBuf {
    log_dir().join(format!("{}.pid", session_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mirror_log_creates_file() {
        let session_id = format!("test-{}", uuid::Uuid::new_v4().simple());
        let mut log = MirrorLog::new(&session_id).unwrap();

        log.write_line(Stream::Stdout, "hello world").unwrap();
        log.write_marker("SESSION STARTED").unwrap();

        let content = std::fs::read_to_string(log.path()).unwrap();
        assert!(content.contains("stdout | hello world"));
        assert!(content.contains("MARKER | SESSION STARTED"));

        let _ = std::fs::remove_file(log.path());
    }

    #[test]
    fn test_log_path_format() {
        let path = log_path("test-session");
        assert!(path.to_string_lossy().contains("test-session.log"));
    }

    #[test]
    fn test_pid_path_format() {
        let path = pid_path("test-session");
        assert!(path.to_string_lossy().contains("test-session.pid"));
    }

    #[cfg(unix)]
    #[test]
    fn test_log_dir_permissions() {
        // Exercise the production path: MirrorLog::new owns the directory
        // creation contract (create_dir_all + chmod 0700). Creating the dir
        // here with std::fs::create_dir_all directly would race the
        // production chmod and assert on umask-default (755) permissions.
        let mut log = MirrorLog::new("perm-check-test").unwrap();
        let dir = log_dir();
        let perms = std::fs::metadata(&dir).unwrap().permissions();
        let mode = perms.mode();
        // Check that the directory has 0o700 permissions (or more restrictive)
        assert_eq!(
            mode & 0o777,
            0o700,
            "log dir should have 0700 permissions, got {:o}",
            mode & 0o777
        );
        let _ = std::fs::remove_file(log.path());
    }
}
