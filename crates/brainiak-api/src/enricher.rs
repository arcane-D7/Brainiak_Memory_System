//! Dependency knowledge enricher.
//!
//! Fetches real documentation from free public APIs:
//! - npm Registry API   → https://registry.npmjs.org/{pkg}
//! - crates.io API      → https://crates.io/api/v1/crates/{crate}
//! - GitHub Releases    → https://api.github.com/repos/{owner}/{repo}/releases
//!
//! Produces rich [`RichFact`] entries — real descriptions, latest-version drift
//! warnings, migration notes, and breaking change excerpts.
//! Trivial "Project X is written in Y" facts are intentionally NOT generated here.

use serde_json::Value;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A rich knowledge fact ready to be stored in the global knowledge base.
#[derive(Debug, Clone)]
pub struct RichFact {
    /// Full, human-readable content.
    pub content: String,
    /// Semantic themes for retrieval (e.g. ["react", "breaking-change"]).
    pub themes: Vec<String>,
    /// Brainiak knowledge category.
    pub category: &'static str,
    /// Short tags (package name, version, source).
    pub tags: Vec<String>,
    /// 0.0–1.0 confidence score.
    pub confidence: f64,
}

// ---------------------------------------------------------------------------
// npm Registry enrichment
// ---------------------------------------------------------------------------

/// Fetch and enrich a single npm package.
/// Returns an empty vec on any network/parse failure (fail-soft).
pub async fn enrich_npm(client: &reqwest::Client, name: &str, used_version: &str) -> Vec<RichFact> {
    let url = format!("https://registry.npmjs.org/{}", name);
    let Ok(resp) = client
        .get(&url)
        .header("Accept", "application/json")
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
    else {
        return vec![];
    };
    let Ok(body) = resp.json::<Value>().await else {
        return vec![];
    };

    let mut facts = Vec::new();
    let pkg_name = body["name"].as_str().unwrap_or(name);
    let description = body["description"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    let homepage = body["homepage"].as_str().unwrap_or("").to_string();
    let latest = body["dist-tags"]["latest"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let license = body["license"].as_str().unwrap_or("").to_string();
    let bugs_url = body["bugs"]["url"].as_str().unwrap_or("").to_string();
    let repo_url = body["repository"]["url"].as_str().unwrap_or("").to_string();

    // ── Main overview fact ──
    if !description.is_empty() {
        let mut content = format!("**{}** (npm) — {}", pkg_name, description);
        if !latest.is_empty()
            && !used_version.is_empty()
            && latest != used_version.trim_start_matches('^').trim_start_matches('~')
        {
            content.push_str(&format!(
                "\nUsed: `{}` · Latest: `{}`",
                used_version, latest
            ));
        }
        if !homepage.is_empty() {
            content.push_str(&format!("\nDocs: {}", homepage));
        }
        if !license.is_empty() {
            content.push_str(&format!("\nLicense: {}", license));
        }
        if !bugs_url.is_empty() {
            content.push_str(&format!("\nIssues: {}", bugs_url));
        }
        facts.push(RichFact {
            content,
            themes: vec![
                pkg_name.to_string(),
                "npm".to_string(),
                "dependency".to_string(),
            ],
            category: "dependency",
            tags: vec![
                pkg_name.to_string(),
                used_version.to_string(),
                "npm".to_string(),
            ],
            confidence: 0.95,
        });
    }

    // ── Version drift warning ──
    if !latest.is_empty() && !used_version.is_empty() {
        let used_clean = used_version.trim_start_matches(['^', '~', '>', '<', '=', ' ']);
        if latest != used_clean && !latest.is_empty() {
            // Only warn on major version bump
            let used_major = used_clean.split('.').next().unwrap_or("0");
            let latest_major = latest.split('.').next().unwrap_or("0");
            if used_major != latest_major {
                facts.push(RichFact {
                    content: format!(
                        "**{}** version drift: project uses `{}` but latest is `{}` (major version bump). Check migration guide at: {}",
                        pkg_name, used_version, latest,
                        if !homepage.is_empty() { homepage.as_str() } else { "https://www.npmjs.com/package/" }
                    ),
                    themes: vec![pkg_name.to_string(), "version-drift".to_string(), "upgrade".to_string()],
                    category: "breaking_change",
                    tags: vec![pkg_name.to_string(), latest.clone()],
                    confidence: 0.9,
                });
            }
        }
    }

    // ── Extract latest version changelog from GitHub releases if repo is on GitHub ──
    let repo_clean = repo_url
        .trim_start_matches("git+")
        .trim_start_matches("git://")
        .trim_start_matches("https://")
        .trim_start_matches("github.com/")
        .trim_end_matches(".git");
    if repo_url.contains("github.com") && repo_clean.contains('/') {
        let gh_facts = fetch_github_release_notes(client, repo_clean, pkg_name, "npm").await;
        facts.extend(gh_facts);
    }

    facts
}

// ---------------------------------------------------------------------------
// crates.io enrichment
// ---------------------------------------------------------------------------

/// Fetch and enrich a single Cargo crate.
pub async fn enrich_crate(
    client: &reqwest::Client,
    name: &str,
    used_version: &str,
) -> Vec<RichFact> {
    let url = format!("https://crates.io/api/v1/crates/{}", name);
    let Ok(resp) = client
        .get(&url)
        .header(
            "User-Agent",
            "brainiak-memory-system/0.1 (knowledge enricher)",
        )
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
    else {
        return vec![];
    };
    let Ok(body) = resp.json::<Value>().await else {
        return vec![];
    };

    let krate = &body["crate"];
    let mut facts = Vec::new();

    let crate_name = krate["id"].as_str().unwrap_or(name);
    let description = krate["description"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    let homepage = krate["homepage"]
        .as_str()
        .or_else(|| krate["documentation"].as_str())
        .unwrap_or("")
        .to_string();
    let repository = krate["repository"].as_str().unwrap_or("").to_string();
    let latest = krate["newest_version"].as_str().unwrap_or("").to_string();
    let downloads = krate["downloads"].as_u64().unwrap_or(0);

    if !description.is_empty() {
        let mut content = format!("**{}** (crates.io) — {}", crate_name, description);
        if !latest.is_empty() && !used_version.is_empty() {
            let used_clean = used_version.trim_start_matches('^');
            if latest != used_clean {
                content.push_str(&format!(
                    "\nUsed: `{}` · Latest: `{}`",
                    used_version, latest
                ));
            }
        }
        if !homepage.is_empty() {
            content.push_str(&format!("\nDocs: {}", homepage));
        }
        if !repository.is_empty() {
            content.push_str(&format!("\nRepo: {}", repository));
        }
        if downloads > 0 {
            content.push_str(&format!(
                "\nTotal downloads: {}",
                format_large_num(downloads)
            ));
        }
        facts.push(RichFact {
            content,
            themes: vec![
                crate_name.to_string(),
                "cargo".to_string(),
                "dependency".to_string(),
            ],
            category: "dependency",
            tags: vec![
                crate_name.to_string(),
                used_version.to_string(),
                "cargo".to_string(),
            ],
            confidence: 0.95,
        });
    }

    // ── Version drift (major) ──
    if !latest.is_empty() && !used_version.is_empty() {
        let used_clean = used_version.trim_start_matches('^');
        let used_major = used_clean.split('.').next().unwrap_or("0");
        let latest_major = latest.split('.').next().unwrap_or("0");
        if used_major != latest_major {
            facts.push(RichFact {
                content: format!(
                    "**{}** (cargo) major version drift: project uses `{}`, latest is `{}`.\nCheck: {}",
                    crate_name, used_version, latest,
                    if !homepage.is_empty() { homepage.as_str() } else { "https://docs.rs/" }
                ),
                themes: vec![crate_name.to_string(), "version-drift".to_string(), "upgrade".to_string()],
                category: "breaking_change",
                tags: vec![crate_name.to_string(), latest.clone()],
                confidence: 0.88,
            });
        }
    }

    // ── GitHub release notes ──
    let repo_clean = repository
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/');
    if repository.contains("github.com") && repo_clean.contains('/') {
        let gh_facts = fetch_github_release_notes(client, repo_clean, crate_name, "cargo").await;
        facts.extend(gh_facts);
    }

    facts
}

// ---------------------------------------------------------------------------
// GitHub releases
// ---------------------------------------------------------------------------

/// Fetch the latest release notes from GitHub (no auth required for public repos).
/// Returns up to 2 facts: latest release overview + any breaking-change lines.
async fn fetch_github_release_notes(
    client: &reqwest::Client,
    owner_repo: &str,
    pkg_name: &str,
    source: &str,
) -> Vec<RichFact> {
    let url = format!(
        "https://api.github.com/repos/{}/releases?per_page=3",
        owner_repo
    );
    let Ok(resp) = client
        .get(&url)
        .header("User-Agent", "brainiak-memory-system/0.1")
        .header("Accept", "application/vnd.github.v3+json")
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
    else {
        return vec![];
    };

    // Respect rate limit — if we got 403/429 silently skip
    if !resp.status().is_success() {
        return vec![];
    }

    let Ok(releases) = resp.json::<Value>().await else {
        return vec![];
    };
    let releases = releases.as_array().cloned().unwrap_or_default();
    let mut facts = Vec::new();

    for release in releases.iter().take(1) {
        let tag = release["tag_name"].as_str().unwrap_or("?");
        let name = release["name"].as_str().unwrap_or(tag);
        let body = release["body"].as_str().unwrap_or("").trim();
        let url = release["html_url"].as_str().unwrap_or("");
        let published = release["published_at"].as_str().unwrap_or("");
        let prerelease = release["prerelease"].as_bool().unwrap_or(false);

        if body.is_empty() {
            continue;
        }
        if prerelease {
            continue;
        }

        // Take first 800 chars of body — truncate at last sentence boundary
        let excerpt = smart_truncate(body, 800);

        facts.push(RichFact {
            content: format!(
                "**{}** — Release `{}` ({}){}\n{}\n→ {}",
                pkg_name,
                name,
                tag,
                if !published.is_empty() {
                    format!(" · {}", &published[..10])
                } else {
                    String::new()
                },
                excerpt,
                url
            ),
            themes: vec![
                pkg_name.to_string(),
                source.to_string(),
                "changelog".to_string(),
                "release".to_string(),
            ],
            category: "documentation",
            tags: vec![pkg_name.to_string(), tag.to_string()],
            confidence: 0.9,
        });

        // Extract breaking-change lines from the release body
        let breaking: Vec<&str> = body
            .lines()
            .filter(|l| {
                let lo = l.to_lowercase();
                lo.contains("breaking")
                    || lo.contains("removed")
                    || lo.contains("deprecated")
                    || lo.contains("migration")
            })
            .take(5)
            .collect();
        if !breaking.is_empty() {
            facts.push(RichFact {
                content: format!(
                    "**{}** `{}` — Breaking / migration notes:\n{}",
                    pkg_name,
                    tag,
                    breaking.join("\n")
                ),
                themes: vec![
                    pkg_name.to_string(),
                    "breaking-change".to_string(),
                    "migration".to_string(),
                ],
                category: "breaking_change",
                tags: vec![pkg_name.to_string(), tag.to_string()],
                confidence: 0.92,
            });
        }
    }

    facts
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn smart_truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    // Try to cut at last paragraph break
    let slice = &s[..max];
    if let Some(pos) = slice.rfind("\n\n") {
        return slice[..pos].to_string() + "\n…";
    }
    if let Some(pos) = slice.rfind('\n') {
        return slice[..pos].to_string() + "\n…";
    }
    slice.to_string() + "…"
}

fn format_large_num(n: u64) -> String {
    if n >= 1_000_000_000 {
        return format!("{:.1}B", n as f64 / 1_000_000_000.0);
    }
    if n >= 1_000_000 {
        return format!("{:.1}M", n as f64 / 1_000_000.0);
    }
    if n >= 1_000 {
        return format!("{:.1}K", n as f64 / 1_000.0);
    }
    n.to_string()
}

// ---------------------------------------------------------------------------
// Deduplication helper
// ---------------------------------------------------------------------------

/// Returns a stable content hash used to avoid inserting duplicate facts.
pub fn fact_hash(content: &str) -> String {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    h.update(content.as_bytes());
    format!("{:x}", h.finalize())[..16].to_string()
}
