//! Output reader for terminal session logs.
//!
//! Reads mirror log files and supports filtering by:
//! - Number of lines
//! - Text content (grep)
//! - Stream type (stdout, stderr, all)
//! - Time (since a given ISO timestamp)

use crate::log::log_path;
use chrono::{DateTime, Utc};
use serde::Serialize;

/// A single log line from a mirror log.
#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    pub timestamp: String,
    pub stream: String,
    pub content: String,
    pub is_marker: bool,
}

/// Result of reading output from a session.
#[derive(Debug, Serialize)]
pub struct OutputResult {
    pub session_id: String,
    pub lines: Vec<LogLine>,
    pub exit_code: Option<i32>,
    pub completed: bool,
    pub log_path: String,
}

/// Read output from a terminal session log.
///
/// # Arguments
/// - `session_id`: The session ID
/// - `max_lines`: Maximum number of lines to return (0 = all)
/// - `filter`: Optional text filter (grep)
/// - `stream_filter`: "stdout", "stderr", or "all"
/// - `since`: Optional ISO timestamp to filter from
pub fn read_output(
    session_id: &str,
    max_lines: usize,
    filter: Option<&str>,
    stream_filter: &str,
    since: Option<&str>,
) -> anyhow::Result<OutputResult> {
    let log_path = log_path(session_id);

    if !log_path.exists() {
        anyhow::bail!("session log not found: {}", log_path.display());
    }

    let content = std::fs::read_to_string(&log_path)?;
    let since_time = if let Some(s) = since {
        Some(DateTime::parse_from_rfc3339(s)?.with_timezone(&Utc))
    } else {
        None
    };

    let mut lines: Vec<LogLine> = Vec::new();
    let mut exit_code: Option<i32> = None;
    let mut completed = false;

    for line in content.lines() {
        // Parse: [ISO timestamp] STREAM | content
        // Or:    [ISO timestamp] MARKER | content

        if let Some(parsed) = parse_log_line(line) {
            // Check time filter
            if let Some(since_time) = &since_time
                && let Ok(line_time) = DateTime::parse_from_rfc3339(&parsed.timestamp)
                && line_time.with_timezone(&Utc) < *since_time
            {
                continue;
            }

            // Check stream filter (skip markers too when filtering to a specific stream)
            if stream_filter != "all" && parsed.stream != stream_filter {
                continue;
            }

            // Check text filter
            if let Some(filter) = filter
                && !parsed.content.contains(filter)
            {
                continue;
            }

            // Check for exit code in markers
            if parsed.is_marker && parsed.content.contains("SESSION ENDED") {
                completed = true;
                // Extract exit code
                if let Some(code_str) = parsed.content.split("exit_code=").nth(1) {
                    let code_str = code_str.split(',').next().unwrap_or("");
                    if let Ok(code) = code_str.parse::<i32>() {
                        exit_code = Some(code);
                    }
                }
            }

            lines.push(parsed);
        }
    }

    // Apply line limit (take last N lines)
    if max_lines > 0 && lines.len() > max_lines {
        lines = lines.into_iter().rev().take(max_lines).rev().collect();
    }

    Ok(OutputResult {
        session_id: session_id.to_string(),
        lines,
        exit_code,
        completed,
        log_path: log_path.to_string_lossy().to_string(),
    })
}

/// Parse a single log line.
fn parse_log_line(line: &str) -> Option<LogLine> {
    // Format: [ISO timestamp] STREAM | content
    // Or:    [ISO timestamp] MARKER | content

    let line = line.trim();
    if !line.starts_with('[') {
        return None;
    }

    let close_bracket = line.find(']')?;
    let timestamp = line[1..close_bracket].to_string();
    let rest = line[close_bracket + 1..].trim_start();

    let pipe_pos = rest.find(" | ")?;
    let stream = rest[..pipe_pos].trim().to_string();
    let content = rest[pipe_pos + 3..].to_string();

    let is_marker = stream == "MARKER";

    Some(LogLine {
        timestamp,
        stream,
        content,
        is_marker,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{MirrorLog, Stream};

    fn create_test_log(session_id: &str) -> anyhow::Result<()> {
        let mut log = MirrorLog::new(session_id)?;
        log.write_line(Stream::Stdout, "hello world")?;
        log.write_line(Stream::Stderr, "error occurred")?;
        log.write_line(Stream::Stdout, "second line")?;
        log.write_marker("SESSION STARTED")?;
        log.write_marker("SESSION ENDED: exit_code=0, timed_out=false")?;
        Ok(())
    }

    #[test]
    fn test_read_output_all() {
        let session_id = format!("test-out-{}", uuid::Uuid::new_v4());
        create_test_log(&session_id).unwrap();

        let result = read_output(&session_id, 0, None, "all", None).unwrap();
        assert!(result.lines.len() >= 5);
        assert!(result.completed);
        assert_eq!(result.exit_code, Some(0));

        let _ = std::fs::remove_file(log_path(&session_id));
    }

    #[test]
    fn test_read_output_filter_stdout() {
        let session_id = format!("test-out-{}", uuid::Uuid::new_v4());
        create_test_log(&session_id).unwrap();

        let result = read_output(&session_id, 0, None, "stdout", None).unwrap();
        // Should only have stdout lines (not stderr, not markers)
        for line in &result.lines {
            assert_eq!(line.stream, "stdout");
        }

        let _ = std::fs::remove_file(log_path(&session_id));
    }

    #[test]
    fn test_read_output_filter_text() {
        let session_id = format!("test-out-{}", uuid::Uuid::new_v4());
        create_test_log(&session_id).unwrap();

        let result = read_output(&session_id, 0, Some("hello"), "all", None).unwrap();
        assert!(result.lines.iter().any(|l| l.content.contains("hello")));

        let _ = std::fs::remove_file(log_path(&session_id));
    }

    #[test]
    fn test_read_output_line_limit() {
        let session_id = format!("test-out-{}", uuid::Uuid::new_v4());
        create_test_log(&session_id).unwrap();

        let result = read_output(&session_id, 2, None, "all", None).unwrap();
        assert!(result.lines.len() <= 2);

        let _ = std::fs::remove_file(log_path(&session_id));
    }

    #[test]
    fn test_read_output_nonexistent_session() {
        let result = read_output("nonexistent-session", 0, None, "all", None);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_log_line() {
        let line = "[2026-06-21T12:00:00Z] stdout | hello world";
        let parsed = parse_log_line(line).unwrap();
        assert_eq!(parsed.stream, "stdout");
        assert_eq!(parsed.content, "hello world");
        assert!(!parsed.is_marker);
    }

    #[test]
    fn test_parse_marker_line() {
        let line = "[2026-06-21T12:00:00Z] MARKER | SESSION STARTED";
        let parsed = parse_log_line(line).unwrap();
        assert_eq!(parsed.stream, "MARKER");
        assert_eq!(parsed.content, "SESSION STARTED");
        assert!(parsed.is_marker);
    }
}
