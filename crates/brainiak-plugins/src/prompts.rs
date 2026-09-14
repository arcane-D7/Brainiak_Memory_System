//! Prompt packs (S81-004).
//!
//! Built-in prompts live as files in `~/.brainiak/prompts/*.md` with
//! frontmatter. Missing files fall back to compiled defaults — user edits
//! and future updates ship without host rebuilds. Loading is deterministic
//! (sorted) to preserve KV-cache stability.

use std::path::{Path, PathBuf};

/// Default prompts dir.
pub fn default_prompts_dir() -> PathBuf {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".brainiak")
        .join("prompts")
}

pub fn prompts_dir(override_path: Option<&Path>) -> PathBuf {
    override_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(default_prompts_dir)
}

/// Compiled fallback prompts (name → content). The same strings the host
/// used when prompts were embedded.
pub fn builtin_default(name: &str) -> Option<&'static str> {
    match name {
        "system-prompt" => Some(
            "You are the Brainiak harness agent. Use the available tools to complete the user's task. Call `finish`-style behavior by responding without tool calls when done.",
        ),
        "triage-rubric" => Some(
            "Classify the task complexity. Reply with ONLY minified JSON: \
             {\"effort\":\"simple|medium|complex|max\",\"rationale\":\"...\"} \
             simple: single-tool lookup or trivial answer; medium: multi-step edit; \
             complex: multi-file refactor with tests; max: architecture-level work.",
        ),
        "distillation" => Some(
            "You distill repeated agent failures into a reusable lesson. \
             Reply with ONLY minified JSON.",
        ),
        "compaction-summary" => Some(
            "Summarize the following agent work so far in <=120 tokens. Preserve tool results, file paths, and errors verbatim where possible.",
        ),
        _ => None,
    }
}

/// Load a prompt by name: override file wins, else the compiled default.
pub fn load_prompt(dir: &Path, name: &str) -> anyhow::Result<String> {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let file = dir.join(format!("{safe}.md"));
    if file.exists() {
        let content = std::fs::read_to_string(&file)?;
        // Strip a leading --- frontmatter block if present.
        let trimmed = content.trim_start();
        if let Some(rest) = trimmed.strip_prefix("---")
            && let Some(end) = rest.find("\n---")
        {
            return Ok(rest[end + 4..].trim_start_matches('\n').to_string());
        }
        return Ok(content);
    }
    builtin_default(name)
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow::anyhow!("unknown prompt '{name}' and no override file"))
}

/// List available prompts: overrides + builtins, sorted.
pub fn list_prompts(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = [
        "system-prompt",
        "triage-rubric",
        "distillation",
        "compaction-summary",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && !names.contains(&stem.to_string())
            {
                names.push(stem.to_string());
            }
        }
    }
    names.sort();
    names
}

/// Reset a prompt override (delete the file, restoring the default).
pub fn reset_prompt(dir: &Path, name: &str) -> anyhow::Result<bool> {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let file = dir.join(format!("{safe}.md"));
    if file.exists() {
        std::fs::remove_file(&file)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "brainiak-prompts-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn fallback_to_builtin() {
        let dir = tmp();
        let p = load_prompt(&dir, "triage-rubric").unwrap();
        assert!(p.contains("Classify the task complexity"));
    }

    #[test]
    fn override_wins_and_resets() {
        let dir = tmp();
        std::fs::write(dir.join("system-prompt.md"), "CUSTOM PROMPT").unwrap();
        assert_eq!(load_prompt(&dir, "system-prompt").unwrap(), "CUSTOM PROMPT");
        assert!(reset_prompt(&dir, "system-prompt").unwrap());
        assert!(
            load_prompt(&dir, "system-prompt")
                .unwrap()
                .contains("Brainiak harness")
        );
    }

    #[test]
    fn frontmatter_stripped() {
        let dir = tmp();
        std::fs::write(
            dir.join("distillation.md"),
            "---\nname: distillation\nversion: 2\n---\nCUSTOM DISTILL",
        )
        .unwrap();
        assert_eq!(load_prompt(&dir, "distillation").unwrap(), "CUSTOM DISTILL");
    }

    #[test]
    fn unknown_prompt_errors() {
        let dir = tmp();
        assert!(load_prompt(&dir, "nope").is_err());
    }

    #[test]
    fn list_is_sorted_and_complete() {
        let dir = tmp();
        let names = list_prompts(&dir);
        assert!(names.contains(&"system-prompt".to_string()));
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }
}
