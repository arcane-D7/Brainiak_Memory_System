//! Skill library — loads and selects skills from an external directory.
//!
//! Skills are stored as `SKILL.md` files in a directory, indexed by an
//! `index.json` file. The library loads the index, selects skills based on
//! a [`SkillFilter`], and loads skill content on demand.
//!
//! Directory structure:
//! ```text
//! ~/.brainiak/skills/
//!   index.json
//!   frontend-patterns/SKILL.md
//!   backend-patterns/SKILL.md
//!   ...
//! ```
//!
//! `index.json` format:
//! ```json
//! {
//!   "skills": [
//!     {
//!       "name": "frontend-patterns",
//!       "description": "Frontend patterns",
//!       "tags": ["react", "nextjs"],
//!       "path": "frontend-patterns/SKILL.md",
//!       "budget_tokens": 1200,
//!       "priority": 80
//!     }
//!   ]
//! }
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::context::profile::SkillFilter;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Skill library error.
#[derive(Debug, thiserror::Error)]
pub enum SkillError {
    #[error("parse error: {0}")]
    Parse(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("skill not found: {0}")]
    NotFound(String),
}

// ---------------------------------------------------------------------------
// Skill index types
// ---------------------------------------------------------------------------

/// An entry in the skill index — metadata about a single skill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillIndexEntry {
    /// The skill name (unique identifier).
    pub name: String,
    /// Human-readable description of the skill.
    pub description: String,
    /// Tags for categorization and filtering.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Path to the SKILL.md file (relative to the index directory or absolute).
    pub path: String,
    /// Maximum tokens budget for this skill's content.
    #[serde(default)]
    pub budget_tokens: u32,
    /// Priority — higher priority skills are kept first when budget is tight.
    #[serde(default)]
    pub priority: u32,
}

/// The skill index file format — a wrapper around a list of skill entries.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillIndex {
    /// The list of skill entries.
    #[serde(default)]
    pub skills: Vec<SkillIndexEntry>,
}

// ---------------------------------------------------------------------------
// Skill library
// ---------------------------------------------------------------------------

/// The skill library — holds indexed skills and loads content on demand.
#[derive(Debug, Clone)]
pub struct SkillLibrary {
    /// The indexed skill entries.
    entries: Vec<SkillIndexEntry>,
    /// The base directory for resolving relative skill paths.
    base_dir: PathBuf,
}

impl SkillLibrary {
    /// Loads the skill library from a directory containing an `index.json`.
    ///
    /// The `index.json` file must contain a [`SkillIndex`] structure.
    /// Skill paths in the index are resolved relative to this directory
    /// (unless they are absolute).
    pub fn load_from_directory(dir: impl AsRef<Path>) -> Result<Self, SkillError> {
        let dir = dir.as_ref();
        let index_path = dir.join("index.json");
        let contents = std::fs::read_to_string(&index_path)
            .map_err(|e| SkillError::Io(format!("failed to read {}: {e}", index_path.display())))?;
        let index: SkillIndex =
            serde_json::from_str(&contents).map_err(|e| SkillError::Parse(e.to_string()))?;
        Ok(Self {
            entries: index.skills,
            base_dir: dir.to_path_buf(),
        })
    }

    /// Creates a skill library from a list of entries (for testing).
    #[cfg(test)]
    pub fn from_entries(entries: Vec<SkillIndexEntry>, base_dir: PathBuf) -> Self {
        Self { entries, base_dir }
    }

    /// Returns the skill entries in this library.
    pub fn entries(&self) -> &[SkillIndexEntry] {
        &self.entries
    }

    /// Returns the number of skills in this library.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the library has no skills.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Selects skills matching the given filter.
    ///
    /// - If `filter.include` is non-empty, only skills matching at least one
    ///   include pattern are selected.
    /// - Skills matching any `filter.exclude` pattern are removed.
    /// - Patterns support `*` wildcards (e.g. `ckm-*`, `*-patterns`).
    ///
    /// Returns references to the matching entries, sorted by priority
    /// (descending).
    pub fn select_skills(&self, filter: &SkillFilter) -> Vec<&SkillIndexEntry> {
        let mut selected: Vec<&SkillIndexEntry> = self
            .entries
            .iter()
            .filter(|entry| {
                // Exclude takes precedence.
                let excluded = filter
                    .exclude
                    .iter()
                    .any(|pattern| wildcard_match(&entry.name, pattern));
                if excluded {
                    return false;
                }
                // If include is non-empty, must match at least one pattern.
                if !filter.include.is_empty() {
                    filter
                        .include
                        .iter()
                        .any(|pattern| wildcard_match(&entry.name, pattern))
                } else {
                    true
                }
            })
            .collect();
        // Sort by priority descending — highest priority first.
        selected.sort_by_key(|b| std::cmp::Reverse(b.priority));
        selected
    }

    /// Loads the content of a skill by name.
    ///
    /// Returns [`SkillError::NotFound`] if the skill is not in the index,
    /// or [`SkillError::Io`] if the file cannot be read.
    pub fn load_skill_content(&self, name: &str) -> Result<String, SkillError> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| SkillError::NotFound(name.to_string()))?;

        let path = if Path::new(&entry.path).is_absolute() {
            PathBuf::from(&entry.path)
        } else {
            self.base_dir.join(&entry.path)
        };

        std::fs::read_to_string(&path)
            .map_err(|e| SkillError::Io(format!("failed to read skill '{name}': {e}")))
    }

    /// Calculates the total budget tokens for a set of skills.
    pub fn total_budget(skills: &[&SkillIndexEntry]) -> u32 {
        skills.iter().map(|s| s.budget_tokens).sum()
    }
}

// ---------------------------------------------------------------------------
// Wildcard matching
// ---------------------------------------------------------------------------

/// Matches a text against a wildcard pattern.
///
/// Supports `*` (match any sequence of characters) and `?` (match any single
/// character). Matching is case-sensitive.
///
/// # Examples
///
/// ```text
/// wildcard_match("frontend-patterns", "frontend-*")  -> true
/// wildcard_match("frontend-patterns", "*-patterns")   -> true
/// wildcard_match("frontend-patterns", "backend-*")    -> false
/// wildcard_match("pdf", "pdf")                       -> true
/// ```
fn wildcard_match(text: &str, pattern: &str) -> bool {
    let text_bytes = text.as_bytes();
    let pattern_bytes = pattern.as_bytes();

    let mut t = 0;
    let mut p = 0;
    let mut star_t = 0;
    let mut star_p: Option<usize> = None;

    while t < text_bytes.len() {
        if p < pattern_bytes.len() && pattern_bytes[p] == b'*' {
            // Record the star position and the text position to backtrack to.
            star_p = Some(p);
            star_t = t;
            p += 1;
        } else if p < pattern_bytes.len()
            && (pattern_bytes[p] == b'?' || pattern_bytes[p] == text_bytes[t])
        {
            t += 1;
            p += 1;
        } else if let Some(sp) = star_p {
            // Backtrack: consume one more character for the star.
            p = sp + 1;
            star_t += 1;
            t = star_t;
        } else {
            return false;
        }
    }

    // Consume trailing stars.
    while p < pattern_bytes.len() && pattern_bytes[p] == b'*' {
        p += 1;
    }

    p == pattern_bytes.len()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// Sets up a temporary skill directory with an index and SKILL.md files.
    fn setup_skill_dir() -> TempDir {
        let dir = TempDir::new().unwrap();
        let index = r#"{
  "skills": [
    {
      "name": "frontend-patterns",
      "description": "Frontend patterns",
      "tags": ["react", "nextjs"],
      "path": "frontend-patterns/SKILL.md",
      "budget_tokens": 1200,
      "priority": 80
    },
    {
      "name": "backend-patterns",
      "description": "Backend patterns",
      "tags": ["rust", "api"],
      "path": "backend-patterns/SKILL.md",
      "budget_tokens": 1000,
      "priority": 70
    },
    {
      "name": "ckm-rust",
      "description": "CKM Rust",
      "tags": ["rust"],
      "path": "ckm-rust/SKILL.md",
      "budget_tokens": 500,
      "priority": 50
    }
  ]
}"#;
        fs::write(dir.path().join("index.json"), index).unwrap();

        // Create SKILL.md files.
        fs::create_dir_all(dir.path().join("frontend-patterns")).unwrap();
        fs::write(
            dir.path().join("frontend-patterns/SKILL.md"),
            "# Frontend Patterns\nUse functional components.",
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("backend-patterns")).unwrap();
        fs::write(
            dir.path().join("backend-patterns/SKILL.md"),
            "# Backend Patterns\nUse async/await.",
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("ckm-rust")).unwrap();
        fs::write(
            dir.path().join("ckm-rust/SKILL.md"),
            "# CKM Rust\nCKM-specific rules.",
        )
        .unwrap();

        dir
    }

    #[test]
    fn loads_from_directory() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        assert_eq!(library.len(), 3);
        assert!(!library.is_empty());
    }

    #[test]
    fn returns_error_for_missing_index() {
        let dir = TempDir::new().unwrap();
        let result = SkillLibrary::load_from_directory(dir.path());
        assert!(result.is_err());
    }

    #[test]
    fn returns_error_for_invalid_json() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("index.json"), "not valid json").unwrap();
        let result = SkillLibrary::load_from_directory(dir.path());
        assert!(result.is_err());
    }

    #[test]
    fn selects_all_skills_with_empty_filter() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter::default();
        let selected = library.select_skills(&filter);
        assert_eq!(selected.len(), 3);
    }

    #[test]
    fn selects_skills_by_include_pattern() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter {
            include: vec!["frontend-*".to_string()],
            exclude: vec![],
        };
        let selected = library.select_skills(&filter);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].name, "frontend-patterns");
    }

    #[test]
    fn selects_skills_by_exact_include() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter {
            include: vec!["backend-patterns".to_string()],
            exclude: vec![],
        };
        let selected = library.select_skills(&filter);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].name, "backend-patterns");
    }

    #[test]
    fn excludes_skills_by_pattern() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter {
            include: vec![],
            exclude: vec!["ckm-*".to_string()],
        };
        let selected = library.select_skills(&filter);
        assert_eq!(selected.len(), 2);
        assert!(selected.iter().all(|s| !s.name.starts_with("ckm-")));
    }

    #[test]
    fn include_and_exclude_combined() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter {
            include: vec!["*".to_string()],
            exclude: vec!["ckm-*".to_string()],
        };
        let selected = library.select_skills(&filter);
        assert_eq!(selected.len(), 2);
        assert!(selected.iter().all(|s| !s.name.starts_with("ckm-")));
    }

    #[test]
    fn selected_skills_sorted_by_priority() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter::default();
        let selected = library.select_skills(&filter);
        // frontend-patterns (80) > backend-patterns (70) > ckm-rust (50)
        assert_eq!(selected[0].name, "frontend-patterns");
        assert_eq!(selected[1].name, "backend-patterns");
        assert_eq!(selected[2].name, "ckm-rust");
    }

    #[test]
    fn loads_skill_content() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let content = library.load_skill_content("frontend-patterns").unwrap();
        assert!(content.contains("Frontend Patterns"));
        assert!(content.contains("functional components"));
    }

    #[test]
    fn returns_error_for_unknown_skill() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let result = library.load_skill_content("unknown-skill");
        assert!(result.is_err());
    }

    #[test]
    fn calculates_total_budget() {
        let dir = setup_skill_dir();
        let library = SkillLibrary::load_from_directory(dir.path()).unwrap();
        let filter = SkillFilter::default();
        let selected = library.select_skills(&filter);
        let total = SkillLibrary::total_budget(&selected);
        assert_eq!(total, 1200 + 1000 + 500);
    }

    #[test]
    fn total_budget_empty() {
        let total = SkillLibrary::total_budget(&[]);
        assert_eq!(total, 0);
    }

    // --- wildcard_match tests ---

    #[test]
    fn wildcard_exact_match() {
        assert!(wildcard_match("pdf", "pdf"));
        assert!(!wildcard_match("pdf", "docx"));
    }

    #[test]
    fn wildcard_prefix_star() {
        assert!(wildcard_match("ckm-rust", "ckm-*"));
        assert!(wildcard_match("ckm-patterns", "ckm-*"));
        assert!(!wildcard_match("frontend-patterns", "ckm-*"));
    }

    #[test]
    fn wildcard_suffix_star() {
        assert!(wildcard_match("frontend-patterns", "*-patterns"));
        assert!(wildcard_match("backend-patterns", "*-patterns"));
        assert!(!wildcard_match("frontend-rules", "*-patterns"));
    }

    #[test]
    fn wildcard_star_only() {
        assert!(wildcard_match("anything", "*"));
        assert!(wildcard_match("", "*"));
    }

    #[test]
    fn wildcard_question_mark() {
        assert!(wildcard_match("abc", "a?c"));
        assert!(!wildcard_match("ac", "a?c"));
        assert!(!wildcard_match("abcd", "a?c"));
    }

    #[test]
    fn wildcard_multiple_stars() {
        assert!(wildcard_match("frontend-patterns-v2", "*-patterns-*"));
        assert!(!wildcard_match("frontend-rules-v2", "*-patterns-*"));
    }

    #[test]
    fn wildcard_empty_pattern() {
        assert!(wildcard_match("", ""));
        assert!(!wildcard_match("text", ""));
        assert!(wildcard_match("", "*"));
    }
}
