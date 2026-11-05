//! Content governance as domain functions (RULE-1).
//!
//! Semantic deduplication, episode→fact consolidation, and retention policy
//! live here and operate through an injected persistence handle. The storage
//! layer implements the handle; this module owns the logic.

use serde::{Deserialize, Serialize};

use crate::embedding::{EmbedRequest, EmbeddingProvider};
use crate::{MemoryError, Result, SemanticFact};

/// Persistence handle required by governance functions.
///
/// Defined in the domain so that `brainiak-storage` can implement it without
/// creating a dependency cycle. Storage-specific types are mapped to domain
/// types at the boundary.
///
/// Synchronous trait: governance logic is CPU-bound decision-making over
/// data fetched through this handle. The storage implementation opens its
/// own short-lived connections per call, so no `Send`/`Sync` bounds are
/// needed on the handle itself.
pub trait MemoryStore {
    /// List all facts for a workspace (full metadata, no pagination —
    /// governance operates on the complete set within scope).
    fn list_all_facts(&self, workspace_id: &str) -> Result<Vec<SemanticFact>>;

    /// Delete facts by id within a workspace.
    fn delete_facts(&self, workspace_id: &str, fact_ids: &[String]) -> Result<()>;

    /// Persist a consolidated fact derived from episodes. Returns the new
    /// fact id.
    fn insert_consolidated_fact(&self, workspace_id: &str, fact: &SemanticFact) -> Result<String>;

    /// List episodes for a workspace older than the given RFC3339 timestamp.
    fn list_episodes_older_than(
        &self,
        workspace_id: &str,
        older_than_rfc3339: &str,
    ) -> Result<Vec<crate::Episode>>;

    /// Delete episodes by id within a workspace.
    fn delete_episodes(&self, workspace_id: &str, episode_ids: &[String]) -> Result<()>;
}

/// Outcome of a semantic deduplication pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeduplicationResult {
    /// Number of duplicate groups found.
    pub groups_found: usize,
    /// Total facts removed (merged into their canonical representative).
    pub facts_removed: usize,
    /// Whether embeddings were used (false = exact-match fallback).
    pub semantic: bool,
}

/// Find and merge duplicate facts within a workspace.
///
/// When an `EmbeddingProvider` is supplied, duplicates are detected by
/// cosine similarity above `semantic_threshold` (default 0.92). Otherwise,
/// exact text match is used as a safe fallback (RULE-4: local_only still
/// governs content).
///
/// For each group of duplicates the oldest fact (by `created_at`) is kept;
/// all others are deleted via the store handle.
pub async fn find_duplicate_facts_semantic(
    store: &dyn MemoryStore,
    embedding_provider: Option<&dyn EmbeddingProvider>,
    workspace_id: &str,
    semantic_threshold: Option<f32>,
) -> Result<DeduplicationResult> {
    let threshold = semantic_threshold.unwrap_or(0.92);
    let facts = store.list_all_facts(workspace_id)?;

    if facts.is_empty() {
        return Ok(DeduplicationResult {
            groups_found: 0,
            facts_removed: 0,
            semantic: embedding_provider.is_some(),
        });
    }

    // Group candidates: either by embedding similarity or exact text.
    let mut to_delete: Vec<String> = Vec::new();
    let mut groups_found = 0usize;

    if let Some(provider) = embedding_provider {
        // Batch embed all fact texts.
        let inputs: Vec<String> = facts.iter().map(|f| f.fact.clone()).collect();
        let response = provider
            .embed(EmbedRequest { inputs })
            .await
            .map_err(|e| MemoryError::IndexError(format!("embedding failed: {e}")))?;

        // Build groups via greedy clustering above threshold.
        let n = facts.len();
        let mut assigned = vec![false; n];
        for i in 0..n {
            if assigned[i] {
                continue;
            }
            let mut cluster = vec![i];
            for (j, emb_j) in response.embeddings.iter().enumerate().take(n).skip(i + 1) {
                if assigned[j] {
                    continue;
                }
                let sim = brainiak_search::cosine_similarity(&response.embeddings[i], emb_j);
                if sim >= threshold {
                    cluster.push(j);
                }
            }
            if cluster.len() > 1 {
                groups_found += 1;
                // Keep the oldest (smallest created_at); delete the rest.
                cluster.sort_by(|&a, &b| facts[a].created_at.cmp(&facts[b].created_at));
                for idx in cluster.into_iter().skip(1) {
                    to_delete.push(facts[idx].id.clone());
                    assigned[idx] = true;
                }
                assigned[i] = true;
            }
        }
    } else {
        // Exact-text fallback: group by normalized fact string.
        use std::collections::HashMap;
        let mut by_text: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, f) in facts.iter().enumerate() {
            by_text.entry(f.fact.clone()).or_default().push(i);
        }
        for (_text, indices) in by_text {
            if indices.len() > 1 {
                groups_found += 1;
                // Sort by created_at ascending; keep first.
                let mut sorted = indices;
                sorted.sort_by(|&a, &b| facts[a].created_at.cmp(&facts[b].created_at));
                for idx in sorted.into_iter().skip(1) {
                    to_delete.push(facts[idx].id.clone());
                }
            }
        }
    }

    let facts_removed = to_delete.len();
    if !to_delete.is_empty() {
        store.delete_facts(workspace_id, &to_delete)?;
    }

    Ok(DeduplicationResult {
        groups_found,
        facts_removed,
        semantic: embedding_provider.is_some(),
    })
}

/// Retention policy for a workspace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RetentionPolicy {
    /// Maximum age of episodes in days before they become eligible for
    /// consolidation/removal. `None` disables time-based retention.
    pub max_episode_age_days: Option<u32>,
}

/// Apply a retention policy to a workspace.
///
/// Episodes older than `max_episode_age_days` are consolidated into a single
/// summary fact and then removed. Returns the number of episodes retired.
pub fn apply_retention_policy(
    store: &dyn MemoryStore,
    workspace_id: &str,
    policy: &RetentionPolicy,
) -> Result<usize> {
    let Some(days) = policy.max_episode_age_days else {
        return Ok(0);
    };

    let cutoff = chrono::Utc::now() - chrono::Duration::days(days as i64);
    let cutoff_str = cutoff.to_rfc3339();

    let old_episodes = store.list_episodes_older_than(workspace_id, &cutoff_str)?;
    if old_episodes.is_empty() {
        return Ok(0);
    }

    // Consolidate: one fact per batch of retired episodes.
    let summaries: Vec<String> = old_episodes
        .iter()
        .map(|ep| format!("[{}] {}", ep.title, ep.summary))
        .collect();
    let consolidated = SemanticFact {
        id: String::new(), // store assigns
        workspace_id: workspace_id.to_string(),
        project_id: None,
        fact: format!(
            "Consolidated {} episode(s) older than {} day(s): {}",
            old_episodes.len(),
            days,
            summaries.join(" | ")
        ),
        evidence: old_episodes.iter().map(|ep| ep.id.clone()).collect(),
        themes: old_episodes
            .iter()
            .flat_map(|ep| ep.themes.iter().cloned())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect(),
        category: "consolidated".to_string(),
        language: None,
        tags: vec!["retention".to_string()],
        confidence: 0.8,
        sensitivity: "normal".to_string(),
        session_id: None,
        source_url: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    store.insert_consolidated_fact(workspace_id, &consolidated)?;

    let ids: Vec<String> = old_episodes.iter().map(|ep| ep.id.clone()).collect();
    store.delete_episodes(workspace_id, &ids)?;

    Ok(old_episodes.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedding::{EmbedResponse, EmbeddingError};
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct InMemoryStore {
        facts: std::sync::Mutex<Vec<SemanticFact>>,
        episodes: std::sync::Mutex<Vec<crate::Episode>>,
    }

    impl InMemoryStore {
        fn new(facts: Vec<SemanticFact>, episodes: Vec<crate::Episode>) -> Self {
            Self {
                facts: std::sync::Mutex::new(facts),
                episodes: std::sync::Mutex::new(episodes),
            }
        }
    }

    impl MemoryStore for InMemoryStore {
        fn list_all_facts(&self, _workspace_id: &str) -> Result<Vec<SemanticFact>> {
            Ok(self.facts.lock().unwrap().clone())
        }

        fn delete_facts(&self, _workspace_id: &str, fact_ids: &[String]) -> Result<()> {
            let mut guard = self.facts.lock().unwrap();
            guard.retain(|f| !fact_ids.contains(&f.id));
            Ok(())
        }

        fn insert_consolidated_fact(
            &self,
            _workspace_id: &str,
            fact: &SemanticFact,
        ) -> Result<String> {
            let id = format!("fact_cons_{}", uuid::Uuid::new_v4());
            let mut stored = fact.clone();
            stored.id = id.clone();
            self.facts.lock().unwrap().push(stored);
            Ok(id)
        }

        fn list_episodes_older_than(
            &self,
            _workspace_id: &str,
            older_than_rfc3339: &str,
        ) -> Result<Vec<crate::Episode>> {
            let guard = self.episodes.lock().unwrap();
            Ok(guard
                .iter()
                .filter(|ep| ep.created_at.as_str() < older_than_rfc3339)
                .cloned()
                .collect())
        }

        fn delete_episodes(&self, _workspace_id: &str, episode_ids: &[String]) -> Result<()> {
            let mut guard = self.episodes.lock().unwrap();
            guard.retain(|ep| !episode_ids.contains(&ep.id));
            Ok(())
        }
    }

    struct MockEmbedder {
        dimension: usize,
        calls: AtomicUsize,
    }

    #[async_trait]
    impl EmbeddingProvider for MockEmbedder {
        async fn embed(
            &self,
            req: EmbedRequest,
        ) -> std::result::Result<EmbedResponse, EmbeddingError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            // Deterministic: identical texts → identical vectors; different → orthogonal.
            use std::collections::HashMap;
            let mut seen: HashMap<String, usize> = HashMap::new();
            let mut next_slot = 0usize;
            let mut embeddings = Vec::with_capacity(req.inputs.len());
            for text in &req.inputs {
                let slot = *seen.entry(text.clone()).or_insert_with(|| {
                    let s = next_slot;
                    next_slot += 1;
                    s
                });
                let mut v = vec![0.0f32; self.dimension];
                if slot < self.dimension {
                    v[slot] = 1.0;
                }
                embeddings.push(v);
            }
            Ok(EmbedResponse {
                embeddings,
                model: "mock".into(),
                dimension: self.dimension,
            })
        }

        fn dimension(&self) -> usize {
            self.dimension
        }

        fn model_id(&self) -> &str {
            "mock"
        }
    }

    fn make_fact(id: &str, text: &str, created_at: &str) -> SemanticFact {
        SemanticFact {
            id: id.into(),
            workspace_id: "ws1".into(),
            project_id: None,
            fact: text.into(),
            evidence: vec![],
            themes: vec![],
            category: "general".into(),
            language: None,
            tags: vec![],
            confidence: 0.9,
            sensitivity: "normal".into(),
            session_id: None,
            source_url: None,
            created_at: created_at.into(),
        }
    }

    #[tokio::test]
    async fn dedup_exact_removes_newer_duplicates() {
        let facts = vec![
            make_fact("f1", "alpha", "2026-01-01T00:00:00Z"),
            make_fact("f2", "alpha", "2026-02-01T00:00:00Z"),
            make_fact("f3", "beta", "2026-01-15T00:00:00Z"),
        ];
        let store = InMemoryStore::new(facts, vec![]);
        let result = find_duplicate_facts_semantic(&store, None, "ws1", None)
            .await
            .unwrap();
        assert_eq!(result.groups_found, 1);
        assert_eq!(result.facts_removed, 1);
        assert!(!result.semantic);
        let remaining = store.list_all_facts("ws1").unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().any(|f| f.id == "f1"));
        assert!(remaining.iter().any(|f| f.id == "f3"));
    }

    #[tokio::test]
    async fn dedup_semantic_clusters_similar_texts() {
        let facts = vec![
            make_fact("f1", "user logged in", "2026-01-01T00:00:00Z"),
            make_fact("f2", "user logged in successfully", "2026-02-01T00:00:00Z"),
            make_fact("f3", "unrelated topic", "2026-01-10T00:00:00Z"),
        ];
        let store = InMemoryStore::new(facts, vec![]);
        let mock = MockEmbedder {
            dimension: 8,
            calls: AtomicUsize::new(0),
        };
        // With distinct vectors for distinct strings, threshold 0.92 yields no merges.
        let result = find_duplicate_facts_semantic(&store, Some(&mock), "ws1", Some(0.92))
            .await
            .unwrap();
        assert!(result.semantic);
        assert_eq!(result.facts_removed, 0);

        // Lower threshold: identical-prefix strings still get distinct slots → no merge.
        // Use same text to force a merge.
        let facts2 = vec![
            make_fact("g1", "same", "2026-01-01T00:00:00Z"),
            make_fact("g2", "same", "2026-03-01T00:00:00Z"),
        ];
        let store2 = InMemoryStore::new(facts2, vec![]);
        let r2 = find_duplicate_facts_semantic(&store2, Some(&mock), "ws1", Some(0.92))
            .await
            .unwrap();
        assert_eq!(r2.groups_found, 1);
        assert_eq!(r2.facts_removed, 1);
    }

    #[tokio::test]
    async fn retention_consolidates_old_episodes() {
        let old = crate::Episode {
            id: "ep_old".into(),
            workspace_id: "ws1".into(),
            title: "Old Title".into(),
            summary: "Old Summary".into(),
            related_events: vec![],
            themes: vec!["t1".into()],
            sensitivity: "normal".into(),
            created_at: "2020-01-01T00:00:00Z".into(),
        };
        let recent = crate::Episode {
            id: "ep_new".into(),
            workspace_id: "ws1".into(),
            title: "New".into(),
            summary: "Recent".into(),
            related_events: vec![],
            themes: vec![],
            sensitivity: "normal".into(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        let store = InMemoryStore::new(vec![], vec![old, recent]);
        let policy = RetentionPolicy {
            max_episode_age_days: Some(1),
        };
        let retired = apply_retention_policy(&store, "ws1", &policy).unwrap();
        assert_eq!(retired, 1);
        let episodes = store.episodes.lock().unwrap();
        assert_eq!(episodes.len(), 1);
        assert_eq!(episodes[0].id, "ep_new");
        let facts = store.facts.lock().unwrap();
        assert_eq!(facts.len(), 1);
        assert!(facts[0].fact.contains("Consolidated"));
    }
}
