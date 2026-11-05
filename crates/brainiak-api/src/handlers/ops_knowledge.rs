//! ops_knowledge handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Ops — Populate Global Knowledge from project tech stacks
// ---------------------------------------------------------------------------

/// Analyze all projects in the workspace, extract tech stack information,
/// and populate the global knowledge base (`memory_facts` with `workspace_id="global"`).
/// This makes project documentation discoverable via `search_global_knowledge`.
pub(crate) async fn ops_populate_global_knowledge(
    State(state): State<SharedState>,
    Path(WorkspaceId { id }): Path<WorkspaceId>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let projects = storage.list_projects(&id)?;
    let base_dir = state.base_dir.clone();

    if projects.is_empty() {
        return Err(anyhow::anyhow!(
            "no projects found in workspace '{}'. Run POST /api/v1/projects/discover first.",
            id
        )
        .into());
    }

    // 1. Load tech stack from the persisted JSON produced by the
    // util-techstack module (`brainiak techstack detect`). The API does not
    // link brainiak-techstack (S90-001 boundary).
    let ts_path = base_dir.join("global").join("techstack.json");
    if !ts_path.exists() {
        return Err(anyhow::anyhow!(
            "techstack not analyzed yet — run: brainiak techstack detect --workspace {}",
            id
        )
        .into());
    }
    let tech_stack: TechStackMirror = serde_json::from_str(&std::fs::read_to_string(&ts_path)?)?;

    // 3. Shared HTTP client for external API enrichment
    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("brainiak-memory-system/0.1 (knowledge-enricher)")
        .build()
        .unwrap_or_default();

    // S90: dispatch via storage bridge instead of brainiak_memory crate
    let storage_for_facts = state.get_storage()?;
    let mut facts_inserted = 0usize;

    // Helper to add a fact
    let add = |storage: &brainiak_storage::Storage,
               pid: Option<&str>,
               fact_text: &str,
               themes: Vec<String>,
               cat: &str,
               lang: Option<&str>,
               tags: Vec<String>,
               conf: f64| {
        storage.add_fact_full(
            "global", pid, fact_text, &themes, cat, lang, &tags, conf, "public", None, None,
        )
    };

    // 4. Collect unique dependencies across all projects (deduped by name+source)
    let mut seen_deps: std::collections::HashMap<(String, String), String> =
        std::collections::HashMap::new();
    for proj in &tech_stack.projects {
        for dep in &proj.dependencies {
            seen_deps
                .entry((dep.name.clone(), dep.source.clone()))
                .or_insert_with(|| dep.version.clone());
        }
    }

    // 5. Enrich dependencies via external registry APIs (npm + crates.io + GitHub)
    let enrichment_limit = 30usize;
    let mut enriched_count = 0usize;
    for ((name, source), version) in seen_deps.iter().take(enrichment_limit) {
        let rich_facts = if source == "npm" {
            enricher::enrich_npm(&http_client, name, version).await
        } else if source == "cargo" {
            enricher::enrich_crate(&http_client, name, version).await
        } else {
            vec![]
        };
        for rf in rich_facts {
            let mut tags = rf.tags.clone();
            tags.push(format!("hash:{}", enricher::fact_hash(&rf.content)));
            if add(
                &storage_for_facts,
                None,
                &rf.content,
                rf.themes,
                rf.category,
                None,
                tags,
                rf.confidence,
            )
            .is_ok()
            {
                facts_inserted += 1;
            }
        }
        enriched_count += 1;
    }

    // 6. Extract knowledge from local documentation files per project
    for proj in &tech_stack.projects {
        let pid = Some(proj.project_name.as_str());
        let proj_lang = if proj.language.is_empty() {
            None
        } else {
            Some(proj.language.as_str())
        };

        if let Ok(root) = std::fs::canonicalize(&proj.root_path) {
            // ── README: section headings with full paragraph bodies + code snippets ──
            for readme_name in &["README.md", "readme.md", "README", "readme"] {
                let readme_path = root.join(readme_name);
                if let Ok(content) = std::fs::read_to_string(&readme_path) {
                    // Extract section content (heading + paragraph body up to 400 chars)
                    let mut current_heading: Option<String> = None;
                    let mut current_body: Vec<&str> = Vec::new();
                    let mut section_count = 0usize;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
                            if let Some(ref heading) = current_heading
                                && section_count < 8
                                && !current_body.is_empty()
                            {
                                let body_text: String = current_body
                                    .iter()
                                    .filter(|l| !l.trim().is_empty())
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let excerpt: String = body_text.chars().take(400).collect();
                                if excerpt.len() > 20 {
                                    add(
                                        &storage_for_facts,
                                        pid,
                                        &format!(
                                            "Docs ({}) — **{}**\n{}",
                                            proj.project_name, heading, excerpt
                                        ),
                                        vec![
                                            "documentation".to_string(),
                                            "project".to_string(),
                                            proj.project_name.clone(),
                                        ],
                                        "documentation",
                                        proj_lang,
                                        vec![proj.project_name.clone(), "readme".to_string()],
                                        0.8,
                                    )
                                    .ok();
                                    facts_inserted += 1;
                                    section_count += 1;
                                }
                            }
                            current_heading =
                                Some(trimmed.trim_start_matches('#').trim().to_string());
                            current_body.clear();
                        } else if current_heading.is_some() {
                            current_body.push(line);
                        }
                    }
                    // Extract fenced code blocks as snippets (first 3)
                    let mut in_block = false;
                    let mut block_lang = String::new();
                    let mut block_lines: Vec<&str> = Vec::new();
                    let mut snippet_count = 0;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("```") {
                            if in_block {
                                if !block_lines.is_empty() && snippet_count < 3 {
                                    let code = block_lines.join("\n");
                                    let preview: String = code.chars().take(300).collect();
                                    let bl = if block_lang.is_empty() {
                                        "code".to_string()
                                    } else {
                                        block_lang.clone()
                                    };
                                    add(
                                        &storage_for_facts,
                                        pid,
                                        &format!(
                                            "Snippet ({}) — {} example:\n```{}\n{}\n```",
                                            proj.project_name, bl, bl, preview
                                        ),
                                        vec![
                                            "snippet".to_string(),
                                            "project".to_string(),
                                            proj.project_name.clone(),
                                        ],
                                        "snippet",
                                        proj_lang,
                                        vec![proj.project_name.clone(), bl.clone()],
                                        0.75,
                                    )
                                    .ok();
                                    facts_inserted += 1;
                                    snippet_count += 1;
                                }
                                block_lines.clear();
                                block_lang.clear();
                                in_block = false;
                            } else {
                                in_block = true;
                                block_lang = trimmed.trim_start_matches('`').trim().to_string();
                            }
                        } else if in_block {
                            block_lines.push(line);
                        }
                        if snippet_count >= 3 {
                            break;
                        }
                    }
                    break; // only process first found README
                }
            }

            // ── CHANGELOG: extract version sections as structured facts ──
            for changelog_name in &["CHANGELOG.md", "changelog.md", "CHANGES.md"] {
                let cl_path = root.join(changelog_name);
                if let Ok(content) = std::fs::read_to_string(&cl_path) {
                    let mut current_version: Option<String> = None;
                    let mut current_body: Vec<String> = Vec::new();
                    let mut version_count = 0usize;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        let is_version_heading = (trimmed.starts_with("## ")
                            || trimmed.starts_with("# "))
                            && (trimmed.contains('[')
                                || trimmed.chars().any(|c| c.is_ascii_digit()));
                        if is_version_heading {
                            if let Some(ref ver) = current_version
                                && version_count < 3
                                && !current_body.is_empty()
                            {
                                let body_text = current_body.join("\n");
                                let (cat, conf) = categorize_changelog_body(&body_text);
                                let excerpt: String = body_text.chars().take(600).collect();
                                add(
                                    &storage_for_facts,
                                    pid,
                                    &format!(
                                        "Changelog ({}) — {}\n{}",
                                        proj.project_name, ver, excerpt
                                    ),
                                    vec![
                                        "changelog".to_string(),
                                        "project".to_string(),
                                        proj.project_name.clone(),
                                        cat.to_string(),
                                    ],
                                    cat,
                                    proj_lang,
                                    vec![proj.project_name.clone(), "changelog".to_string()],
                                    conf,
                                )
                                .ok();
                                facts_inserted += 1;
                                version_count += 1;
                            }
                            current_version =
                                Some(trimmed.trim_start_matches('#').trim().to_string());
                            current_body.clear();
                        } else if current_version.is_some() && !trimmed.is_empty() {
                            current_body.push(line.to_string());
                        }
                    }
                    break;
                }
            }

            // ── ARCHITECTURE.md: section headings with full paragraph bodies ──
            for arch_name in &["ARCHITECTURE.md", "architecture.md", "DESIGN.md"] {
                let arch_path = root.join(arch_name);
                if let Ok(content) = std::fs::read_to_string(&arch_path) {
                    let mut current_heading: Option<String> = None;
                    let mut current_body: Vec<&str> = Vec::new();
                    let mut section_count = 0usize;
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
                            if let Some(ref heading) = current_heading
                                && section_count < 6
                                && !current_body.is_empty()
                            {
                                let body_text: String = current_body
                                    .iter()
                                    .filter(|l| !l.trim().is_empty())
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let excerpt: String = body_text.chars().take(400).collect();
                                if excerpt.len() > 20 {
                                    add(
                                        &storage_for_facts,
                                        pid,
                                        &format!(
                                            "Architecture ({}) — **{}**\n{}",
                                            proj.project_name, heading, excerpt
                                        ),
                                        vec![
                                            "architecture".to_string(),
                                            "project".to_string(),
                                            proj.project_name.clone(),
                                        ],
                                        "architecture",
                                        proj_lang,
                                        vec![proj.project_name.clone(), "architecture".to_string()],
                                        0.85,
                                    )
                                    .ok();
                                    facts_inserted += 1;
                                    section_count += 1;
                                }
                            }
                            current_heading =
                                Some(trimmed.trim_start_matches('#').trim().to_string());
                            current_body.clear();
                        } else if current_heading.is_some() {
                            current_body.push(line);
                        }
                    }
                    break;
                }
            }
        }
    }

    Ok(Json(serde_json::json!({
        "ok": true,
        "workspace_id": id,
        "projects_analyzed": tech_stack.projects.len(),
        "languages_detected": tech_stack.detected_languages,
        "unique_deps_enriched": enriched_count,
        "facts_inserted": facts_inserted,
    })))
}

/// Local mirror of the persisted techstack.json schema (kept in sync with
/// brainiak-techstack's serialization; avoids linking the crate).
#[derive(serde::Deserialize)]
struct TechStackMirror {
    projects: Vec<ProjStackMirror>,
    detected_languages: Vec<String>,
}

#[derive(serde::Deserialize)]
struct ProjStackMirror {
    project_name: String,
    root_path: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    dependencies: Vec<DepMirror>,
}

#[derive(serde::Deserialize)]
struct DepMirror {
    name: String,
    source: String,
    #[serde(default)]
    version: String,
}

/// Classify a changelog body section and return (category, confidence).
pub(crate) fn categorize_changelog_body(body: &str) -> (&'static str, f64) {
    let lo = body.to_lowercase();
    if lo.contains("breaking")
        || lo.contains("migration")
        || lo.contains("removed")
        || lo.contains("deprecated")
    {
        ("breaking_change", 0.88)
    } else if lo.contains("security") || lo.contains("vulnerability") || lo.contains("cve") {
        ("security", 0.92)
    } else if lo.contains("fix") || lo.contains("bug") || lo.contains("patch") {
        ("known_bug", 0.78)
    } else if lo.contains("perf")
        || lo.contains("optim")
        || lo.contains("faster")
        || lo.contains("speed")
    {
        ("performance", 0.78)
    } else {
        ("documentation", 0.75)
    }
}

// ---------------------------------------------------------------------------
