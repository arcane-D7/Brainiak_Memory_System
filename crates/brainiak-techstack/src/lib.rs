//! Tech stack analysis crate for Brainiak.
//!
//! Scans workspace projects for dependency manifests (`Cargo.toml`,
//! `package.json`, `pyproject.toml`, `go.mod`, etc.) and extracts
//! the technology stack — languages, frameworks, libraries, and build tools.
//!
//! Results are stored in the global knowledge base for agent and subagent
//! consumption (documentation fetching, CVE checking, etc.).

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TechStack {
    pub workspace_id: String,
    pub projects: Vec<ProjectStack>,
    pub global_dependencies: Vec<Dependency>,
    pub detected_languages: Vec<String>,
    pub build_tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectStack {
    pub project_id: String,
    pub project_name: String,
    pub root_path: String,
    pub language: String,
    pub framework: Option<String>,
    pub dependencies: Vec<Dependency>,
    pub dev_dependencies: Vec<Dependency>,
    pub build_tool: Option<String>,
    pub test_framework: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dependency {
    pub name: String,
    pub version: String,
    pub source: String, // "cargo", "npm", "pip", "go", etc.
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnownVulnerability {
    pub dependency_name: String,
    pub cve_id: Option<String>,
    pub severity: String,
    pub description: String,
    pub fixed_in: Option<String>,
}

// ---------------------------------------------------------------------------
// Manifest detection
// ---------------------------------------------------------------------------

/// Detect all dependency manifest files in a directory tree.
pub fn detect_manifests(root: &PathBuf) -> Vec<(String, PathBuf)> {
    let mut manifests = Vec::new();
    let known_manifests = [
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        "requirements.txt",
        "go.mod",
        "build.gradle",
        "build.gradle.kts",
        "pom.xml",
        "Gemfile",
        "Makefile",
        "CMakeLists.txt",
        "composer.json",
    ];

    for entry in WalkDir::new(root)
        .max_depth(5)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let name = entry.file_name().to_string_lossy();
        if known_manifests.contains(&name.as_ref()) {
            manifests.push((
                name.into_owned(),
                entry.path().to_path_buf(),
            ));
        }
    }
    manifests
}

// ---------------------------------------------------------------------------
// Tech stack extraction
// ---------------------------------------------------------------------------

/// Analyze all projects in a workspace and build a complete tech stack report.
pub fn analyze_workspace(
    projects: &[brainiak_core::Project],
    workspace_id: &str,
) -> Result<TechStack> {
    let project_list = projects.to_vec();
    let mut project_stacks: Vec<ProjectStack> = Vec::new();
    let mut global_deps: Vec<Dependency> = Vec::new();
    let mut detected_languages: Vec<String> = Vec::new();
    let mut build_tools: Vec<String> = Vec::new();

    for project in &project_list {
        let root = PathBuf::from(&project.root_path);
        if !root.exists() {
            continue;
        }

        let manifests = detect_manifests(&root);
        let mut deps: Vec<Dependency> = Vec::new();
        let mut dev_deps: Vec<Dependency> = Vec::new();
        let mut language = String::new();
        let mut framework: Option<String> = None;
        let mut build_tool: Option<String> = None;
        let mut test_framework: Option<String> = None;

        for (manifest_name, path) in &manifests {
            match manifest_name.as_str() {
                "Cargo.toml" => {
                    language = "Rust".to_string();
                    build_tool = Some("cargo".to_string());
                    if let Ok(d) = parse_cargo_toml(path) {
                        deps.extend(d);
                    }
                }
                "package.json" => {
                    language = if language.is_empty() {
                        "JavaScript/TypeScript".to_string()
                    } else {
                        language
                    };
                    if let Ok((d, dd, fw, tf)) = parse_package_json(path) {
                        deps.extend(d);
                        dev_deps.extend(dd);
                        framework = fw.or(framework);
                        test_framework = tf.or(test_framework);
                    }
                }
                "pyproject.toml" => {
                    if language.is_empty() {
                        language = "Python".to_string();
                    }
                    build_tool = Some("pip/poetry/uv".to_string());
                    if let Ok(d) = parse_pyproject_toml(path) {
                        deps.extend(d);
                    }
                }
                "go.mod" => {
                    if language.is_empty() {
                        language = "Go".to_string();
                    }
                    build_tool = Some("go".to_string());
                }
                "requirements.txt" if language.is_empty() => {
                    language = "Python".to_string();
                }
                _ => {}
            }
        }

        if !language.is_empty() && !detected_languages.contains(&language) {
            detected_languages.push(language.clone());
        }
        if let Some(ref bt) = build_tool
            && !build_tools.contains(bt)
        {
            build_tools.push(bt.clone());
        }

        project_stacks.push(ProjectStack {
            project_id: project.id.clone(),
            project_name: project.name.clone(),
            root_path: project.root_path.clone(),
            language,
            framework,
            dependencies: deps.clone(),
            dev_dependencies: dev_deps,
            build_tool,
            test_framework,
        });

        global_deps.extend(deps);
    }

    Ok(TechStack {
        workspace_id: workspace_id.to_string(),
        projects: project_stacks,
        global_dependencies: global_deps,
        detected_languages,
        build_tools,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn detect_manifests_in_test_dir() {
        let tmp = std::env::temp_dir().join("brainiak-techstack-test");
        let _ = std::fs::create_dir_all(&tmp);
        let cargo_tmp = tmp.join("Cargo.toml");
        let mut f = std::fs::File::create(&cargo_tmp).unwrap();
        f.write_all(b"[package]\nname=\"test\"\n").unwrap();
        let manifests = detect_manifests(&tmp);
        assert_eq!(manifests.len(), 1);
        assert_eq!(manifests[0].0, "Cargo.toml");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn analyze_workspace_skips_missing_projects() {
        let projects = vec![brainiak_core::Project {
            id: "p1".into(),
            workspace_id: "ws1".into(),
            name: "missing".into(),
            root_path: "/nonexistent/path".into(),
            relative_label: String::new(),
            repo_url: None,
            git_remote: None,
            git_branch: None,
            git_commit: None,
            role: brainiak_core::ProjectRole::Unknown,
            language_stack_json: None,
            frameworks_json: None,
            package_manager: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }];
        let stack = analyze_workspace(&projects, "ws1").unwrap();
        assert!(stack.projects.is_empty(), "missing projects should be skipped");
    }
}

// ---------------------------------------------------------------------------
// Parser helpers
// ---------------------------------------------------------------------------

fn parse_cargo_toml(path: &PathBuf) -> Result<Vec<Dependency>> {
    let content = std::fs::read_to_string(path)?;
    let mut deps = Vec::new();
    let mut in_deps = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[dependencies]" {
            in_deps = true;
            continue;
        }
        if trimmed.starts_with('[') && in_deps {
            in_deps = false;
            continue;
        }
        if in_deps && !trimmed.is_empty() && !trimmed.starts_with('#')
            && let Some(name) = trimmed.split('=').next()
        {
            let name = name.trim().trim_matches('"');
            if !name.is_empty() {
                deps.push(Dependency {
                    name: name.to_string(),
                    version: "latest".to_string(),
                    source: "cargo".to_string(),
                });
            }
        }
    }
    Ok(deps)
}

/// Return type for `parse_package_json`: (deps, dev_deps, framework, test_framework).
type PackageJsonResult = (Vec<Dependency>, Vec<Dependency>, Option<String>, Option<String>);

fn parse_package_json(
    path: &PathBuf,
) -> Result<PackageJsonResult> {
    let content = std::fs::read_to_string(path)?;
    let v: serde_json::Value = serde_json::from_str(&content)?;

    let deps = extract_json_deps(&v, "dependencies", "npm");
    let dev_deps = extract_json_deps(&v, "devDependencies", "npm");

    let framework = v["dependencies"]
        .as_object()
        .and_then(|deps| {
            if deps.contains_key("react") || deps.contains_key("next") {
                Some("React".to_string())
            } else if deps.contains_key("vue") {
                Some("Vue".to_string())
            } else if deps.contains_key("@angular/core") {
                Some("Angular".to_string())
            } else if deps.contains_key("svelte") {
                Some("Svelte".to_string())
            } else {
                None
            }
        });

    let test_fw = v["devDependencies"]
        .as_object()
        .and_then(|deps| {
            if deps.contains_key("jest") {
                Some("Jest".to_string())
            } else if deps.contains_key("vitest") {
                Some("Vitest".to_string())
            } else if deps.contains_key("mocha") {
                Some("Mocha".to_string())
            } else {
                None
            }
        });

    Ok((deps, dev_deps, framework, test_fw))
}

fn parse_pyproject_toml(path: &PathBuf) -> Result<Vec<Dependency>> {
    let content = std::fs::read_to_string(path)?;
    let mut deps = Vec::new();
    let mut in_deps = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[project]" || trimmed.starts_with("[tool.poetry.dependencies]") {
            in_deps = true;
            continue;
        }
        if trimmed.starts_with('[') && in_deps {
            in_deps = false;
            continue;
        }
        if in_deps && trimmed.contains('=') {
            let name = trimmed.split('=').next().unwrap_or("").trim().trim_matches('"');
            if !name.is_empty() && !name.starts_with('#') {
                deps.push(Dependency {
                    name: name.to_string(),
                    version: "latest".to_string(),
                    source: "pip".to_string(),
                });
            }
        }
    }
    Ok(deps)
}

fn extract_json_deps(v: &serde_json::Value, key: &str, source: &str) -> Vec<Dependency> {
    v[key]
        .as_object()
        .map(|deps| {
            deps.iter()
                .map(|(name, ver)| Dependency {
                    name: name.clone(),
                    version: ver.as_str().unwrap_or("*").to_string(),
                    source: source.to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Store tech stack in global knowledge
// ---------------------------------------------------------------------------

/// Persist the tech stack analysis to a JSON file in the brainiak home directory.
pub fn store_tech_stack(home: &Path, stack: &TechStack) -> Result<()> {
    let dir = home.join("global");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("techstack.json");
    let json = serde_json::to_string_pretty(stack)?;
    std::fs::write(&path, json)?;
    Ok(())
}

/// Retrieve a previously stored tech stack.
pub fn load_tech_stack(home: &Path) -> Result<Option<TechStack>> {
    let path = home.join("global").join("techstack.json");
    if path.exists() {
        let json = std::fs::read_to_string(&path)?;
        Ok(Some(serde_json::from_str(&json)?))
    } else {
        Ok(None)
    }
}