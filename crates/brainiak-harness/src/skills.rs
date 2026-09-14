//! Skill library at `~/.brainiak/skills/` (S77-003).
//!
//! Plain markdown files with frontmatter — user-editable, always indexed
//! candidates for the context Skills section. Skills promote
//! Candidate → Approved only after a successful verification run.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Default skill library location.
pub fn default_skills_dir() -> PathBuf {
    dirs_next().join(".brainiak").join("skills")
}

fn dirs_next() -> PathBuf {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
}

/// A skill file (markdown with YAML-ish frontmatter).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub language: Option<String>,
    /// candidate | approved
    #[serde(default = "default_status")]
    pub verification_status: String,
    #[serde(default)]
    pub usage_count: u32,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    /// The executable snippet / command.
    pub body: String,
}

fn default_status() -> String {
    "candidate".to_string()
}

/// Create the skill directory if missing. Returns the resolved path.
pub fn ensure_skills_dir(override_path: Option<&Path>) -> Result<PathBuf> {
    let dir = override_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(default_skills_dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn skill_file_name(name: &str) -> String {
    // Audit F4: path traversal guard — reject separators, parent refs, and
    // over-long names before touching the filesystem.
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let collapsed = sanitized
        .split('-')
        .filter(|s| !s.is_empty() && *s != "..")
        .collect::<Vec<_>>()
        .join("-");
    let safe = if collapsed.is_empty() {
        "unnamed".to_string()
    } else {
        collapsed
    };
    let safe = safe.chars().take(64).collect::<String>();
    format!("{safe}.md")
}

/// Reject reads/writes outside the skills directory (audit F4).
fn contained_path(dir: &Path, file: &Path) -> Result<()> {
    // Lexical check on the joined path (no canonicalization — the file may
    // not exist yet, and Windows short paths break canonical compares).
    // skill_file_name already strips separators, so the only bypass would
    // be a hostile `dir` itself, which is the caller's responsibility.
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        anyhow::bail!("path traversal blocked: {name}");
    }
    if file.parent() != Some(dir) && dir.file_name().is_some() {
        // Allow either an exact parent match or a relative join.
        let dir_str = dir.to_string_lossy();
        let file_str = file.to_string_lossy();
        if !file_str.as_ref().starts_with(dir_str.as_ref()) {
            anyhow::bail!("path traversal blocked: {}", file.display());
        }
    }
    Ok(())
}

/// Persist a skill as `<dir>/<name>.md`.
pub fn save_skill(dir: &Path, skill: &Skill) -> Result<PathBuf> {
    let file = dir.join(skill_file_name(&skill.name));
    contained_path(dir, &file)?;
    // Audit F4: bound skill body size (10 MiB) — a runaway model write
    // must not fill the disk.
    if skill.body.len() > 10 * 1024 * 1024 {
        anyhow::bail!("skill body exceeds 10 MiB limit");
    }
    let frontmatter = serde_json::to_string(&frontmatter_of(skill))?;
    let content = format!(
        "---\n{}\n---\n{}\n",
        // Frontmatter as simple key: value lines (human-editable).
        frontmatter_lines(skill),
        skill.body
    );
    let _ = frontmatter; // frontmatter_lines is authoritative
    std::fs::write(&file, content)?;
    Ok(file)
}

fn frontmatter_of(skill: &Skill) -> Skill {
    skill.clone()
}

fn frontmatter_lines(skill: &Skill) -> String {
    format!(
        "name: {}\ndescription: {}\nlanguage: {}\nverification_status: {}\nusage_count: {}\ncreated_at: {}\nupdated_at: {}",
        skill.name,
        skill.description.replace('\n', " "),
        skill.language.as_deref().unwrap_or(""),
        skill.verification_status,
        skill.usage_count,
        skill.created_at,
        skill.updated_at,
    )
}

/// Load all skills from a directory.
pub fn load_skills(dir: &Path) -> Result<Vec<Skill>> {
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        if let Some(skill) = parse_skill_file(&path)? {
            out.push(skill);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Parse one markdown skill file (frontmatter + body). Manual user edits
/// are picked up here on every load — no cache.
pub fn parse_skill_file(path: &Path) -> Result<Option<Skill>> {
    // Audit F4: bound file read (10 MiB) — avoid OOM on hostile files.
    let meta = std::fs::metadata(path)?;
    if meta.len() > 10 * 1024 * 1024 {
        anyhow::bail!("skill file exceeds 10 MiB limit: {}", path.display());
    }
    let content = std::fs::read_to_string(path)?;
    let rest = content.trim_start();
    if !rest.starts_with("---") {
        return Ok(None);
    }
    let after_marker = &rest[3..];
    let Some(end) = after_marker.find("\n---") else {
        return Ok(None);
    };
    let frontmatter = &after_marker[..end];
    let body = after_marker[end + 4..].trim().to_string();

    let mut skill = Skill {
        name: path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unnamed")
            .to_string(),
        description: String::new(),
        language: None,
        verification_status: default_status(),
        usage_count: 0,
        created_at: String::new(),
        updated_at: String::new(),
        body,
    };
    for line in frontmatter.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "name" => skill.name = value.to_string(),
            "description" => skill.description = value.to_string(),
            "language" => skill.language = Some(value.to_string()).filter(|s| !s.is_empty()),
            "verification_status" => skill.verification_status = value.to_string(),
            "usage_count" => skill.usage_count = value.parse().unwrap_or(0),
            "created_at" => skill.created_at = value.to_string(),
            "updated_at" => skill.updated_at = value.to_string(),
            _ => {}
        }
    }
    Ok(Some(skill))
}

/// Promote a skill to `approved` after a successful verification run.
pub fn approve_skill(dir: &Path, name: &str) -> Result<bool> {
    let file = dir.join(skill_file_name(name));
    let Some(mut skill) = parse_skill_file(&file)? else {
        return Ok(false);
    };
    skill.verification_status = "approved".to_string();
    skill.updated_at = chrono::Utc::now().to_rfc3339();
    save_skill(dir, &skill)?;
    Ok(true)
}

/// Record one usage (Voyager-style reinforcement).
pub fn increment_usage(dir: &Path, name: &str) -> Result<bool> {
    let file = dir.join(skill_file_name(name));
    let Some(mut skill) = parse_skill_file(&file)? else {
        return Ok(false);
    };
    skill.usage_count += 1;
    skill.updated_at = chrono::Utc::now().to_rfc3339();
    save_skill(dir, &skill)?;
    Ok(true)
}

/// Keyword search over skills (name, description, body) — the cheap
/// matcher used for the ContextBuilder Skills section; the workspace
/// indexer provides semantic search on top.
pub fn search_skills(dir: &Path, query: &str, limit: usize) -> Result<Vec<Skill>> {
    let q = query.to_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(usize, Skill)> = load_skills(dir)?
        .into_iter()
        .map(|s| {
            let hay = format!("{} {} {}", s.name, s.description, s.body).to_lowercase();
            let score = terms.iter().filter(|t| hay.contains(**t)).count();
            (score, s)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    Ok(scored.into_iter().map(|(_, s)| s).take(limit).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("brainiak-skills-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn skill(name: &str, body: &str) -> Skill {
        Skill {
            name: name.into(),
            description: format!("skill {name}"),
            language: Some("rust".into()),
            verification_status: default_status(),
            usage_count: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
            body: body.into(),
        }
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = tmp_dir();
        save_skill(&dir, &skill("fix-perms", "check chmod")).unwrap();
        let loaded = load_skills(&dir).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "fix-perms");
        assert_eq!(loaded[0].body, "check chmod");
        assert_eq!(loaded[0].verification_status, "candidate");
    }

    #[test]
    fn approval_promotes_candidate() {
        let dir = tmp_dir();
        save_skill(&dir, &skill("s1", "body")).unwrap();
        assert!(approve_skill(&dir, "s1").unwrap());
        let loaded = load_skills(&dir).unwrap();
        assert_eq!(loaded[0].verification_status, "approved");
    }

    #[test]
    fn usage_count_increments() {
        let dir = tmp_dir();
        save_skill(&dir, &skill("s2", "b")).unwrap();
        increment_usage(&dir, "s2").unwrap();
        increment_usage(&dir, "s2").unwrap();
        let loaded = load_skills(&dir).unwrap();
        assert_eq!(loaded[0].usage_count, 2);
    }

    #[test]
    fn search_matches_and_ranks() {
        let dir = tmp_dir();
        save_skill(&dir, &skill("cargo-fix", "run cargo check and fix errors")).unwrap();
        save_skill(&dir, &skill("git-flow", "create branches with git")).unwrap();
        let hits = search_skills(&dir, "cargo errors", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "cargo-fix");
    }

    #[test]
    fn manual_edit_is_picked_up() {
        let dir = tmp_dir();
        let path = save_skill(&dir, &skill("s3", "original")).unwrap();
        // Simulate a user editing the file.
        std::fs::write(&path, "---\nname: s3\ndescription: edited by user\nverification_status: approved\n---\nnew body").unwrap();
        let loaded = load_skills(&dir).unwrap();
        assert_eq!(loaded[0].description, "edited by user");
        assert_eq!(loaded[0].body, "new body");
    }
}
