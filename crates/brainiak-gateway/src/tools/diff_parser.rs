//! Unified diff parser for apply_patch tool.
//!
//! Ported from brainiak-mcp to provide proper diff parsing instead of
//! raw file overwrite.

use std::fmt;

/// Errors that can occur during diff parsing.
#[derive(Debug)]
pub enum DiffError {
    MalformedHunk(String),
    LineOutOfRange { expected: usize, actual: usize },
}

impl fmt::Display for DiffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiffError::MalformedHunk(msg) => write!(f, "malformed hunk: {msg}"),
            DiffError::LineOutOfRange { expected, actual } => {
                write!(f, "line out of range: expected {expected}, got {actual}")
            }
        }
    }
}

impl std::error::Error for DiffError {}

/// Apply a unified diff to original file content.
///
/// Supports standard unified diff format with `@@` hunk headers.
/// Hunks are applied bottom-to-top so that earlier line numbers
/// remain valid after later changes.
pub fn apply_unified_diff(original: &str, patch: &str) -> Result<String, DiffError> {
    let mut lines = original.lines().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut hunks: Vec<(usize, Vec<(char, String)>)> = Vec::new();

    let mut in_hunk = false;
    let mut old_start = 0usize;
    let mut hunk_lines: Vec<(char, String)> = Vec::new();

    for line in patch.lines() {
        if line.starts_with("@@") {
            // Flush previous hunk
            if in_hunk {
                hunks.push((old_start, hunk_lines));
            }
            in_hunk = true;
            hunk_lines = Vec::new();
            if let Some(caps) = parse_hunk_header(line) {
                old_start = caps.0.saturating_sub(1);
            }
        } else if in_hunk
            && (line.starts_with(' ') || line.starts_with('+') || line.starts_with('-'))
        {
            hunk_lines.push((line.chars().next().unwrap_or(' '), line[1..].to_string()));
        } else if in_hunk && line.is_empty() {
            hunk_lines.push((' ', "".to_string()));
        }
    }
    if in_hunk {
        hunks.push((old_start, hunk_lines));
    }

    // Apply hunks in reverse order (bottom-to-top) to preserve line indices
    for (start, hunk) in hunks.into_iter().rev() {
        apply_hunk(&mut lines, start, &hunk);
    }

    Ok(lines.join("\n"))
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    // Parse "@@ -start,count +start,count @@"
    let trimmed = line.trim();
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let old = parts[1].trim_start_matches('-');
    let new = parts[2].trim_start_matches('+');
    let parse_range = |s: &str| {
        let mut it = s.split(',');
        let start = it.next()?.parse().ok()?;
        let count = it.next().and_then(|c| c.parse().ok()).unwrap_or(1);
        Some((start, count))
    };
    let (old_start, old_count) = parse_range(old)?;
    let (new_start, new_count) = parse_range(new)?;
    Some((old_start, old_count, new_start, new_count))
}

fn apply_hunk(lines: &mut Vec<String>, start: usize, hunk: &[(char, String)]) {
    let mut idx = start;
    for (kind, text) in hunk.iter() {
        match kind {
            ' ' => {
                // Context line — advance
                idx += 1;
            }
            '-' if idx < lines.len() => {
                // Remove line at idx
                lines.remove(idx);
            }
            '+' => {
                // Insert line at idx
                lines.insert(idx, text.to_string());
                idx += 1;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_simple_insertion() {
        let original = "line1\nline3";
        let patch = "@@ -1,2 +1,3 @@\n line1\n+line2\n line3";
        let result = apply_unified_diff(original, patch).unwrap();
        assert_eq!(result, "line1\nline2\nline3");
    }

    #[test]
    fn test_apply_simple_deletion() {
        let original = "line1\nline2\nline3";
        let patch = "@@ -1,3 +1,2 @@\n line1\n-line2\n line3";
        let result = apply_unified_diff(original, patch).unwrap();
        assert_eq!(result, "line1\nline3");
    }

    #[test]
    fn test_apply_multiple_hunks() {
        let original = "a\nb\nc\nd\ne";
        let patch = "@@ -1,2 +1,3 @@\n a\n+A\n b\n@@ -4,2 +5,3 @@\n d\n+D\n e";
        let result = apply_unified_diff(original, patch).unwrap();
        assert_eq!(result, "a\nA\nb\nc\nd\nD\ne");
    }

    #[test]
    fn test_empty_patch_returns_original() {
        let original = "line1\nline2";
        let result = apply_unified_diff(original, "").unwrap();
        assert_eq!(result, "line1\nline2");
    }
}
