//! Thin persistence bridges for the memory domain.
//!
//! S106-002: governance logic (semantic dedup, consolidation, retention) now
//! lives in `brainiak_memory::governance`. These bridges keep only the raw
//! CRUD SQL needed by API handlers and expose a scoped handle so the domain
//! can operate through it (RULE-1: domain owns the logic; storage stays thin).

use crate::Storage;
use anyhow::Result;
use rusqlite::params;

impl Storage {
    // --- memory (raw events / episodes / facts) ---

    // --- deletion helpers (UX-2402) ---

    pub fn delete_conversation(&self, workspace_id: &str, conv_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM conversations WHERE id = ?1 AND workspace_id = ?2",
            params![conv_id, workspace_id],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // S106-002 governance entry points (RULE-1: logic in the domain,
    // storage stays a thin handle).
    // ------------------------------------------------------------------

    /// Run domain semantic deduplication for a workspace.
    ///
    /// Delegates to `brainiak_memory::governance::find_duplicate_facts_semantic`
    /// with this `Storage` as the `MemoryStore` handle. When no embedding
    /// provider is injected, the domain falls back to exact-text grouping —
    /// same result shape as the legacy exact-match bridge.
    pub async fn run_semantic_dedup(
        &self,
        workspace_id: &str,
        provider: Option<&dyn brainiak_memory::EmbeddingProvider>,
        threshold: Option<f32>,
    ) -> Result<brainiak_memory::DeduplicationResult, anyhow::Error> {
        Ok(
            brainiak_memory::find_duplicate_facts_semantic(self, provider, workspace_id, threshold)
                .await?,
        )
    }

    /// Run domain retention/consolidation for a workspace.
    pub async fn run_retention(
        &self,
        workspace_id: &str,
        policy: &brainiak_memory::RetentionPolicy,
    ) -> Result<usize, anyhow::Error> {
        Ok(brainiak_memory::apply_retention_policy(
            self,
            workspace_id,
            policy,
        )?)
    }
}
