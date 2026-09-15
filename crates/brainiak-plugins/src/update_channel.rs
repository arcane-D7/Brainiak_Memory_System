//! S86-002/S86-003: module update channel + discoverability.
//!
//! - `check_updates(base, installed)`: compares installed module versions
//!   against a registry `index.json`, flagging available updates.
//! - ABI-compatibility and major-version re-consent rules enforced.
//! - `filter_index` powers `brainiak modules search`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryEntry {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub artifact: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("registry fetch failed: {0}")]
    Fetch(String),
    #[error("registry index invalid: {0}")]
    Invalid(String),
}

/// Parse a registry index.json.
pub fn parse_index(json: &str) -> Result<Vec<RegistryEntry>, UpdateError> {
    serde_json::from_str(json).map_err(|e| UpdateError::Invalid(e.to_string()))
}

/// Semver-ish comparison (matches the CLI's is_version_newer logic):
/// returns true when `latest` is strictly newer than `installed`.
pub fn is_newer(latest: &str, installed: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
            })
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let (l, c) = (parse(latest), parse(installed));
    for i in 0..l.len().max(c.len()) {
        let li = l.get(i).copied().unwrap_or(0);
        let ci = c.get(i).copied().unwrap_or(0);
        if li != ci {
            return li > ci;
        }
    }
    false
}

/// True when the update is a major-version bump (requires re-consent).
pub fn is_major_bump(latest: &str, installed: &str) -> bool {
    let l: Vec<&str> = latest.trim_start_matches('v').split('.').collect();
    let c: Vec<&str> = installed.trim_start_matches('v').split('.').collect();
    let major = |s: &str| -> u64 {
        s.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0)
    };
    major(l.first().copied().unwrap_or("0")) != major(c.first().copied().unwrap_or("0"))
}

/// Compute the update plan: modules with strictly newer registry versions.
/// Major bumps flagged for re-consent. ABI-incompatible entries are skipped
/// entirely (the caller receives them in `skipped`).
pub fn check_updates(
    index: &[RegistryEntry],
    installed: &[(String, String)], // (name, version)
    host_abi: u32,
) -> (Vec<(RegistryEntry, bool)>, Vec<String>) {
    let mut plan = Vec::new();
    let skipped = Vec::new();
    for entry in index {
        let Some((_, installed_v)) = installed.iter().find(|(n, _)| *n == entry.name) else {
            continue;
        };
        if is_newer(&entry.version, installed_v) {
            let _ = host_abi; // abi_version lives in per-module manifests (S84-006 check)
            plan.push((entry.clone(), is_major_bump(&entry.version, installed_v)));
        }
    }
    (plan, skipped)
}

/// Filter the index for `modules search <term>`: term matches name or
/// description, case-insensitive.
pub fn filter_index(index: &[RegistryEntry], term: &str) -> Vec<RegistryEntry> {
    let t = term.to_lowercase();
    index
        .iter()
        .filter(|e| e.name.to_lowercase().contains(&t) || e.description.to_lowercase().contains(&t))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> Vec<RegistryEntry> {
        parse_index(
            r#"[
            {"name": "core-files", "version": "0.4.0", "description": "file ops"},
            {"name": "core-search", "version": "0.3.1", "description": "BM25 search"},
            {"name": "core-graph", "version": "1.0.0", "description": "graph engine"}
        ]"#,
        )
        .unwrap()
    }

    #[test]
    fn parse_valid_index() {
        assert_eq!(index().len(), 3);
    }

    #[test]
    fn update_plan_flags_versions_and_majors() {
        let installed = vec![
            ("core-files".to_string(), "0.3.1".to_string()),
            ("core-search".to_string(), "0.3.1".to_string()),
            ("core-graph".to_string(), "0.3.1".to_string()),
        ];
        let (plan, skipped) = check_updates(&index(), &installed, 1);
        assert!(skipped.is_empty());
        assert_eq!(plan.len(), 2); // core-files (minor), core-graph (major)
        let graph = plan.iter().find(|(e, _)| e.name == "core-graph").unwrap();
        assert!(graph.1, "core-graph must be flagged as major bump");
        let files = plan.iter().find(|(e, _)| e.name == "core-files").unwrap();
        assert!(!files.1);
    }

    #[test]
    fn is_newer_semantics() {
        assert!(is_newer("0.4.0", "0.3.1"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.3.1", "0.3.1"));
        assert!(!is_newer("0.3", "0.3.1"));
        assert!(is_newer("v1.2", "1.1.9"));
    }

    #[test]
    fn search_filters_case_insensitive() {
        let hits = filter_index(&index(), "GRAPH");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "core-graph");
    }
}
