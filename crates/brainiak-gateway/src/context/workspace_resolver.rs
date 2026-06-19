//! Workspace resolver — determines which project workspace is active.
//!
//! The gateway needs to know which project is active to load the correct
//! project profile, skills, and rules. Resolution happens in two stages:
//!
//! 1. **Alias-based** — the model alias encodes the workspace:
//!    `brainiak/{workspace}/{profile}` (e.g. `brainiak/home_app/debug`)
//! 2. **Prompt-based fallback** — if the alias doesn't encode a workspace,
//!    scan the prompt content for project paths (e.g. `C:/Users/.../Projects/home_app`)
//!
//! If neither stage resolves a workspace, a clear error is returned.

use regex::Regex;
use std::sync::OnceLock;

use crate::canonical::BrainiakCanonicalMessage;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Workspace resolution error.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    /// The workspace could not be resolved from the alias or prompt content.
    #[error("workspace could not be resolved from alias '{alias}' or prompt content")]
    Unresolved { alias: String },
}

// ---------------------------------------------------------------------------
// Workspace resolver
// ---------------------------------------------------------------------------

/// Resolves the active workspace from a model alias or prompt content.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceResolver;

impl WorkspaceResolver {
    /// Creates a new workspace resolver.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Resolves the workspace from a model alias.
    ///
    /// Aliases follow the format `brainiak/{workspace}/{profile}`.
    /// Returns `None` if the alias doesn't match the expected format.
    ///
    /// # Examples
    ///
    /// ```
    /// use brainiak_gateway::context::WorkspaceResolver;
    ///
    /// let resolver = WorkspaceResolver::new();
    /// assert_eq!(
    ///     resolver.resolve_from_alias("brainiak/home_app/debug"),
    ///     Some("home_app".to_string())
    /// );
    /// assert_eq!(resolver.resolve_from_alias("gpt-4"), None);
    /// ```
    pub fn resolve_from_alias(&self, alias: &str) -> Option<String> {
        let parts: Vec<&str> = alias.split('/').collect();
        if parts.len() >= 2 && parts[0] == "brainiak" {
            let workspace = parts[1];
            if !workspace.is_empty() {
                return Some(workspace.to_string());
            }
        }
        None
    }

    /// Resolves the workspace from prompt content by scanning for project paths.
    ///
    /// Looks for patterns like:
    /// - `C:/Users/.../Projects/project_name` (Windows)
    /// - `/home/user/projects/project_name` (Unix)
    /// - `/home/user/project_name` (Unix, no projects dir)
    ///
    /// Returns `None` if no project path is found in the messages.
    pub fn resolve_from_prompt(&self, messages: &[BrainiakCanonicalMessage]) -> Option<String> {
        let regex = path_regex();

        for msg in messages {
            for caps in regex.captures_iter(&msg.content) {
                // Group 1: path after Projects/projects directory
                // Group 2: path after /home/user/ or /home/user/projects/
                if let Some(m) = caps.get(1).or_else(|| caps.get(2)) {
                    let project = m.as_str().trim_end_matches(['/', '\\']);
                    if !project.is_empty() {
                        return Some(project.to_string());
                    }
                }
            }
        }
        None
    }

    /// Resolves the workspace by trying alias first, then prompt content.
    ///
    /// Returns a [`WorkspaceError::Unresolved`] if neither method succeeds.
    pub fn resolve(
        &self,
        alias: &str,
        messages: &[BrainiakCanonicalMessage],
    ) -> Result<String, WorkspaceError> {
        if let Some(ws) = self.resolve_from_alias(alias) {
            return Ok(ws);
        }
        if let Some(ws) = self.resolve_from_prompt(messages) {
            return Ok(ws);
        }
        Err(WorkspaceError::Unresolved {
            alias: alias.to_string(),
        })
    }
}

// ---------------------------------------------------------------------------
// Path regex
// ---------------------------------------------------------------------------

/// Returns the compiled path regex, initializing it on first use.
fn path_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        // Match either:
        // 1. Projects/project_name or projects/project_name (Windows or Unix)
        // 2. /home/user/projects/project_name or /home/user/project_name (Unix)
        Regex::new(
            r#"(?:Projects|projects)[\\/]([^\\/\"'\s]+)|/home/[^/]+/(?:projects/)?([^/\"'\s]+)"#,
        )
        .expect("invalid workspace path regex")
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn user_msg(content: &str) -> BrainiakCanonicalMessage {
        BrainiakCanonicalMessage {
            role: "user".to_string(),
            content: content.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn resolves_from_alias_three_parts() {
        let resolver = WorkspaceResolver::new();
        assert_eq!(
            resolver.resolve_from_alias("brainiak/home_app/debug"),
            Some("home_app".to_string())
        );
        assert_eq!(
            resolver.resolve_from_alias("brainiak/llm-worker/fast"),
            Some("llm-worker".to_string())
        );
    }

    #[test]
    fn resolves_from_alias_two_parts() {
        let resolver = WorkspaceResolver::new();
        assert_eq!(
            resolver.resolve_from_alias("brainiak/home_app"),
            Some("home_app".to_string())
        );
    }

    #[test]
    fn returns_none_for_non_brainiak_alias() {
        let resolver = WorkspaceResolver::new();
        assert_eq!(resolver.resolve_from_alias("gpt-4"), None);
        assert_eq!(resolver.resolve_from_alias("openai/gpt-4"), None);
        assert_eq!(resolver.resolve_from_alias(""), None);
    }

    #[test]
    fn returns_none_for_brainiak_prefix_only() {
        let resolver = WorkspaceResolver::new();
        assert_eq!(resolver.resolve_from_alias("brainiak"), None);
        assert_eq!(resolver.resolve_from_alias("brainiak/"), None);
    }

    #[test]
    fn resolves_from_prompt_windows_path() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg(
            "Look at C:/Users/mafsc/Documents/Projects/home_app/src/main.rs",
        )];
        assert_eq!(
            resolver.resolve_from_prompt(&messages),
            Some("home_app".to_string())
        );
    }

    #[test]
    fn resolves_from_prompt_windows_backslash_path() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg(
            "Check C:\\Users\\mafsc\\Documents\\Projects\\brainiak\\Cargo.toml",
        )];
        assert_eq!(
            resolver.resolve_from_prompt(&messages),
            Some("brainiak".to_string())
        );
    }

    #[test]
    fn resolves_from_prompt_unix_projects_path() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg("Look at /home/user/projects/my_app/src/main.rs")];
        assert_eq!(
            resolver.resolve_from_prompt(&messages),
            Some("my_app".to_string())
        );
    }

    #[test]
    fn resolves_from_prompt_unix_home_path() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg("Check /home/user/my_app/src/main.rs")];
        assert_eq!(
            resolver.resolve_from_prompt(&messages),
            Some("my_app".to_string())
        );
    }

    #[test]
    fn returns_none_when_no_path_found() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg("Hello, how are you?")];
        assert_eq!(resolver.resolve_from_prompt(&messages), None);
    }

    #[test]
    fn returns_none_for_empty_messages() {
        let resolver = WorkspaceResolver::new();
        assert_eq!(resolver.resolve_from_prompt(&[]), None);
    }

    #[test]
    fn resolve_tries_alias_first() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg("Some message without paths")];
        let result = resolver.resolve("brainiak/home_app/debug", &messages);
        assert_eq!(result.unwrap(), "home_app");
    }

    #[test]
    fn resolve_falls_back_to_prompt() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg(
            "Look at C:/Users/mafsc/Documents/Projects/home_app/src/main.rs",
        )];
        // Non-brainiak alias, but prompt has a path
        let result = resolver.resolve("gpt-4", &messages);
        assert_eq!(result.unwrap(), "home_app");
    }

    #[test]
    fn resolve_returns_error_when_both_fail() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![user_msg("Hello, no paths here")];
        let result = resolver.resolve("gpt-4", &messages);
        assert!(result.is_err());
    }

    #[test]
    fn resolve_scans_multiple_messages() {
        let resolver = WorkspaceResolver::new();
        let messages = vec![
            user_msg("Hello"),
            user_msg("No path here either"),
            user_msg("Check /home/user/projects/late_discovery/file.rs"),
        ];
        assert_eq!(
            resolver.resolve_from_prompt(&messages),
            Some("late_discovery".to_string())
        );
    }
}
