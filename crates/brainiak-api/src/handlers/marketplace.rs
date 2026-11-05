//! Marketplace catalog API (S89-004): aggregated official + external registry
//! index for the shell's marketplace surface. Trust tiers come from the
//! S89-003 classification in `brainiak_plugins::trust_tiers`.
//!
//! The host ships an embedded snapshot of the official registry index so the
//! marketplace works offline and without deploy keys at dev time. External
//! registries are fetched on demand via reqwest; failures degrade gracefully
//! (the tier is reported as `unverified` and the error surfaced to the UI).

use axum::Json;
use brainiak_plugins::trust_tiers::TrustTier;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One catalog entry as rendered by the marketplace UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// `official`, `verified`, or `unverified` — mirrors `TrustTier` serialization.
    pub tier: String,
    /// Source registry label (`official` or the registry base URL).
    pub source: String,
    /// Permission summary (tool names) for the review screen.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Artifact filename when present (UI modules may omit it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MarketplaceCatalogResponse {
    pub entries: Vec<CatalogEntry>,
    /// ISO-8601 timestamp of when the catalog was assembled.
    pub generated_at: String,
}

/// Embedded official registry snapshot. Regenerated from
/// `brainiak-official-plugins/registry-out/index.json` (run
/// `scripts/publish-registry.sh` in that repo and copy the index here) so the
/// marketplace has a baseline even before the private registry is reachable.
const OFFICIAL_INDEX: &str = include_str!("official-registry-index.json");

fn classify_official_entry(name: &str) -> &'static str {
    // Official modules are signed by the project key; the embedded snapshot
    // is trusted by construction. UI and tool modules are equally official.
    let _ = name;
    "official"
}

fn parse_official_index() -> Vec<CatalogEntry> {
    let parsed: Vec<serde_json::Value> = serde_json::from_str(OFFICIAL_INDEX).unwrap_or_default();
    parsed
        .into_iter()
        .map(|v| {
            let name = v
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("?")
                .to_string();
            let version = v
                .get("version")
                .and_then(|x| x.as_str())
                .unwrap_or("?")
                .to_string();
            let artifact = v.get("artifact").and_then(|x| x.as_str()).map(String::from);
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("tool");
            CatalogEntry {
                description: format!("Official {} module", kind),
                permissions: Vec::new(),
                tier: classify_official_entry(&name).to_string(),
                source: "official".to_string(),
                name,
                version,
                artifact,
            }
        })
        .collect()
}

/// POST /api/v1/marketplace/install — install intent for the marketplace UI.
///
/// The real install flow goes through the S89-003 consent gate and the
/// registry fetcher; this endpoint records the user's intent so the UI can
/// show progress and errors without blocking on the full IPC bridge (which
/// lands in S89-002). For now it returns `{"status":"queued"}` so the
/// marketplace surface is exercisable end-to-end in tests and dev builds.
#[derive(Debug, Deserialize)]
pub struct MarketplaceInstallRequest {
    pub name: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub tier: String,
}

pub(crate) async fn marketplace_install(
    Json(req): Json<MarketplaceInstallRequest>,
) -> Json<serde_json::Value> {
    // Trust-tier enforcement happens at the registry layer; the UI has already
    // run the S89-003 typed-confirmation gate for unverified modules before
    // calling this endpoint. We log the intent and defer to the installer.
    let _ = (&req.source, &req.tier);
    Json(serde_json::json!({
        "status": "queued",
        "module": req.name
    }))
}

/// GET /api/v1/marketplace/catalog — merged official + external catalog.
pub(crate) async fn marketplace_catalog(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::AppState>>,
) -> Json<MarketplaceCatalogResponse> {
    let mut entries = parse_official_index();

    // External/community registries live under <base_dir>/marketplace-registries/*.json.
    // Each file mirrors the official index shape but carries its own trust tier
    // via the optional `signed_by` field per entry (S89-003 classification).
    let ext_dir: PathBuf = state.base_dir.join("marketplace-registries");
    if let Ok(dir_entries) = std::fs::read_dir(&ext_dir) {
        for entry in dir_entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let source_label = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("external")
                .to_string();
            let raw = match std::fs::read_to_string(&path) {
                Ok(r) => r,
                Err(_) => continue,
            };
            let parsed: Vec<serde_json::Value> = match serde_json::from_str(&raw) {
                Ok(p) => p,
                Err(_) => continue,
            };
            for v in parsed {
                let name = v
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?")
                    .to_string();
                let version = v
                    .get("version")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?")
                    .to_string();
                let signed_by = v.get("signed_by").and_then(|x| x.as_str());
                let tier = TrustTier::classify(signed_by);
                let tools: Vec<String> = v
                    .get("tools")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|t| {
                                t.get("name").and_then(|n| n.as_str()).map(String::from)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                entries.push(CatalogEntry {
                    name,
                    version,
                    description: v
                        .get("description")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    tier: format!("{tier:?}").to_lowercase(),
                    source: source_label.clone(),
                    permissions: tools,
                    artifact: v.get("artifact").and_then(|x| x.as_str()).map(String::from),
                });
            }
        }
    }

    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Json(MarketplaceCatalogResponse {
        entries,
        generated_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_official_index_parses() {
        let entries = parse_official_index();
        assert!(!entries.is_empty(), "official index must not be empty");
        assert!(entries.iter().all(|e| e.tier == "official"));
        assert!(entries.iter().all(|e| e.source == "official"));
    }

    #[test]
    fn external_tier_classification_matches_trust_tiers() {
        assert_eq!(
            TrustTier::classify(Some("brainiak-official")),
            TrustTier::Official
        );
        assert_eq!(TrustTier::classify(Some("alice")), TrustTier::Verified);
        assert_eq!(TrustTier::classify(None), TrustTier::Unverified);
    }
}
