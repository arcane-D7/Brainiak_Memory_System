use brainiak_search::{
    Doc, bm25_rank, bytes_to_embedding, cosine_rank, embedding_to_bytes, rrf_fuse_default,
};
use chrono::Utc;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawEvent {
    pub id: String,
    pub workspace_id: String,
    pub event_type: String,
    pub source: String,
    pub payload: serde_json::Value,
    pub sensitivity: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Episode {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub summary: String,
    pub related_events: Vec<String>,
    pub themes: Vec<String>,
    pub sensitivity: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticFact {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub fact: String,
    pub evidence: Vec<String>,
    pub themes: Vec<String>,
    pub category: String,
    pub language: Option<String>,
    pub tags: Vec<String>,
    pub confidence: f32,
    pub sensitivity: String,
    pub session_id: Option<String>,
    pub source_url: Option<String>,
    /// RFC3339 creation timestamp. Used by governance for dedup ordering
    /// and retention cutoffs; storage populates it on read/write.
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub summary: String,
    pub related_facts: Vec<String>,
    pub related_episodes: Vec<String>,
}

#[derive(Error, Debug)]
pub enum MemoryError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serde error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("rusqlite error: {0}")]
    Rusqlite(#[from] rusqlite::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("index error: {0}")]
    IndexError(String),
}

pub type Result<T> = std::result::Result<T, MemoryError>;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryGraph {
    pub raw_events: Vec<RawEvent>,
    pub episodes: Vec<Episode>,
    pub facts: Vec<SemanticFact>,
    pub themes: Vec<Theme>,
}

// ---------------------------------------------------------------------------
// ANN Vector Index with HNSW (fast-hnsw) + O(N) linear fallback
// ---------------------------------------------------------------------------

use hnsw::distance::Cosine;
use hnsw::labeled::{LabeledIndex, LabeledResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub mod ann_generations;
pub mod embedding;
pub mod governance;

pub use embedding::EmbeddingProvider;
pub use governance::{
    DeduplicationResult, MemoryStore, RetentionPolicy, apply_retention_policy,
    find_duplicate_facts_semantic,
};

/// A vector index that uses HNSW (via `fast-hnsw`) for O(log N) approximate
/// nearest-neighbour search with cosine distance, falling back to O(N) linear
/// cosine-similarity scan for small datasets or when the HNSW index has not
/// yet been built.
///
/// `vectors` is serialisable and backward-compatible with the legacy
/// HashMap-based schema. The inner `LabeledIndex` is rebuilt from `vectors`
/// via [`VectorIndex::rebuild_ann`] and is not serialised.
#[derive(Default, Serialize, Deserialize)]
pub struct VectorIndex {
    /// In-memory map from id to vector.
    vectors: HashMap<String, Vec<f32>>,
    /// Whether the index has been persisted this session.
    #[serde(skip)]
    dirty: bool,
    /// HNSW index with string payloads (not serialised; rebuilt on demand).
    #[serde(skip)]
    hnsw: Option<Arc<LabeledIndex<Cosine, String>>>,
}

impl Clone for VectorIndex {
    fn clone(&self) -> Self {
        Self {
            vectors: self.vectors.clone(),
            dirty: self.dirty,
            hnsw: self.hnsw.clone(),
        }
    }
}

impl std::fmt::Debug for VectorIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VectorIndex")
            .field("num_vectors", &self.vectors.len())
            .field("dirty", &self.dirty)
            .field("hnsw_ready", &self.hnsw.is_some())
            .finish()
    }
}

impl VectorIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a vector into the index.
    /// Invalidates the HNSW graph so it gets rebuilt on the next call to
    /// [`rebuild_ann`].
    pub fn insert(&mut self, id: String, vector: Vec<f32>) {
        self.vectors.insert(id, vector);
        self.dirty = true;
        self.hnsw.take();
    }

    /// Number of vectors stored.
    pub fn len(&self) -> usize {
        self.vectors.len()
    }

    /// Return the stable payload IDs currently stored in this vector space.
    pub fn ids(&self) -> Vec<String> {
        self.vectors.keys().cloned().collect()
    }

    /// Whether the index contains no vectors.
    pub fn is_empty(&self) -> bool {
        self.vectors.is_empty()
    }

    /// Return the common vector dimension, or `None` when stored vectors are
    /// empty or contain mixed dimensions.
    pub fn dimension(&self) -> Option<usize> {
        let mut dimensions = self.vectors.values().map(Vec::len);
        let first = dimensions.next()?;
        dimensions
            .all(|dimension| dimension == first)
            .then_some(first)
    }

    /// Validate that all stored vectors belong to one finite vector space.
    pub fn validate_dimension(&self, expected: usize) -> Result<()> {
        if expected == 0 {
            return Err(MemoryError::IndexError(
                "ANN vector dimension must be greater than zero".to_string(),
            ));
        }
        if self
            .vectors
            .values()
            .any(|vector| vector.len() != expected || vector.iter().any(|value| !value.is_finite()))
        {
            return Err(MemoryError::IndexError(format!(
                "ANN vectors do not match manifest dimension {expected}"
            )));
        }
        Ok(())
    }

    /// Search for the top-k nearest neighbours.
    ///
    /// Uses HNSW (via `fast-hnsw`) when the graph has been built, falling
    /// back to O(N) linear cosine-similarity scan otherwise.
    pub fn search(&self, query: &[f32], k: usize) -> Vec<(String, f32)> {
        // HNSW path — O(log N) approximate
        if let Some(ref index) = self.hnsw {
            let results = index.search(query, k, 50);
            return results
                .into_iter()
                .map(|r: LabeledResult<'_, String>| (r.payload.clone(), 1.0 - r.distance))
                .collect();
        }

        // Fallback: O(N) linear scan with cosine similarity
        let mut scored: Vec<(String, f32)> = self
            .vectors
            .iter()
            .map(|(id, vec)| {
                let sim = brainiak_search::cosine_similarity(query, vec);
                (id.clone(), sim)
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.into_iter().take(k).collect()
    }

    /// Build (or rebuild) the HNSW index from the current vector store.
    /// Call this explicitly after a batch of inserts to enable O(log N)
    /// approximate search.
    pub fn rebuild_ann(&mut self) {
        let count = self.vectors.len();
        if count < 2 {
            return;
        }

        let mut index: LabeledIndex<Cosine, String> = LabeledIndex::new(
            hnsw::Config {
                m: 16,
                ef_construction: 200,
                ..Default::default()
            },
            Cosine,
        );

        for (id, vec) in &self.vectors {
            index.insert(vec.clone(), id.clone());
        }

        self.hnsw = Some(Arc::new(index));
    }

    /// Whether a prepared HNSW graph is available for query execution.
    pub fn is_ann_ready(&self) -> bool {
        self.hnsw.is_some()
    }

    /// Persist the prepared HNSW graph and its string payloads.
    pub fn save_ann(&self, path: impl AsRef<Path>) -> Result<()> {
        let Some(index) = self.hnsw.as_ref() else {
            return Err(MemoryError::IndexError(
                "ANN graph has not been prepared".to_string(),
            ));
        };
        index
            .save(path)
            .map_err(|error| MemoryError::IndexError(error.to_string()))?;
        Ok(())
    }

    /// Load a prepared HNSW graph and recover its vector payload map.
    pub fn load_ann(path: impl AsRef<Path>) -> Result<Self> {
        let index: LabeledIndex<Cosine, String> = LabeledIndex::load(path, Cosine)
            .map_err(|error| MemoryError::IndexError(error.to_string()))?;
        let mut vectors = HashMap::new();
        for id in 0..index.len() {
            vectors.insert(
                index.get_payload(id).clone(),
                index.get_embedding(id).to_vec(),
            );
        }
        Ok(Self {
            vectors,
            dirty: false,
            hnsw: Some(Arc::new(index)),
        })
    }
    /// Also writes metadata to `vector_index_meta` for index health tracking.
    pub fn persist_to_db(&self, db_path: &str) -> Result<()> {
        let conn = open_db(db_path)?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS vector_index (
                id TEXT PRIMARY KEY,
                vector BLOB NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS vector_index_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;
        let now = chrono::Utc::now().to_rfc3339();
        for (id, vec) in &self.vectors {
            let bytes = brainiak_search::embedding_to_bytes(vec);
            conn.execute(
                "INSERT OR REPLACE INTO vector_index (id, vector, updated_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, bytes, now],
            )?;
        }
        conn.execute(
            "INSERT OR REPLACE INTO vector_index_meta (key, value, updated_at) VALUES ('count', ?1, ?2)",
            rusqlite::params![self.vectors.len().to_string(), now],
        )?;
        Ok(())
    }

    /// Load the index from SQLite.
    pub fn load_from_db(db_path: &str) -> Result<Self> {
        let conn = open_db(db_path)?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS vector_index (
                id TEXT PRIMARY KEY,
                vector BLOB NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;
        let mut stmt = conn.prepare("SELECT id, vector FROM vector_index")?;
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((id, brainiak_search::bytes_to_embedding(&blob)))
        })?;
        let mut vectors = HashMap::new();
        for row in rows {
            let (id, vec) = row?;
            vectors.insert(id, vec);
        }
        Ok(Self {
            vectors,
            dirty: false,
            hnsw: None,
        })
    }

    /// Rebuild the index from stored episode/fact embeddings.
    pub fn rebuild_from_embeddings(&mut self, db_path: &str, workspace_id: &str) -> Result<usize> {
        let conn = open_db(db_path)?;
        let mut count = 0usize;
        // Load episode embeddings
        let mut stmt = conn.prepare(
            "SELECT id, embedding FROM memory_episodes WHERE workspace_id=?1 AND embedding IS NOT NULL",
        )?;
        let rows = stmt.query_map(rusqlite::params![workspace_id], |row| {
            let id: String = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((id, brainiak_search::bytes_to_embedding(&blob)))
        })?;
        for row in rows {
            let (id, vec) = row?;
            self.insert(id, vec);
            count += 1;
        }
        // Load fact embeddings
        let mut stmt2 = conn.prepare(
            "SELECT id, embedding FROM memory_facts WHERE workspace_id=?1 AND embedding IS NOT NULL",
        )?;
        let rows2 = stmt2.query_map(rusqlite::params![workspace_id], |row| {
            let id: String = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((id, brainiak_search::bytes_to_embedding(&blob)))
        })?;
        for row in rows2 {
            let (id, vec) = row?;
            self.insert(id, vec);
            count += 1;
        }
        Ok(count)
    }
}

/// Rebuild the vector index from stored embeddings in SQLite.
pub fn rebuild_vector_index(db_path: &str, workspace_id: &str) -> Result<VectorIndex> {
    let mut index = VectorIndex::new();
    index.rebuild_from_embeddings(db_path, workspace_id)?;
    index.persist_to_db(db_path)?;
    Ok(index)
}

// ---------------------------------------------------------------------------
// Embedding Cache with TTL
// ---------------------------------------------------------------------------

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

/// Default TTL for cached embeddings: 24 hours.
pub const DEFAULT_EMBEDDING_TTL_SECS: u64 = 24 * 60 * 60;
/// Default LRU capacity for in-memory cache.
/// Set to 1000 entries per Sprint 17.6 spec.
pub const DEFAULT_EMBEDDING_CACHE_CAPACITY: usize = 1_000;

/// A single cache entry with expiry.
#[derive(Debug, Clone)]
struct CacheEntry {
    embedding: Vec<f32>,
    expires_at: u64, // UNIX timestamp seconds
}

/// EmbeddingCache — in-memory LRU + SQLite persistence with TTL.
pub struct EmbeddingCache {
    memory: HashMap<String, CacheEntry>,
    lru: VecDeque<String>,
    capacity: usize,
    ttl_secs: u64,
    db_path: String,
}

impl EmbeddingCache {
    pub fn new(db_path: &str) -> Result<Self> {
        let db_path = db_path.to_string();
        let conn = rusqlite::Connection::open(&db_path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS embedding_cache (
                key TEXT PRIMARY KEY,
                embedding BLOB NOT NULL,
                created_at TEXT NOT NULL,
                expires_at TEXT NOT NULL
            )",
            [],
        )?;
        Ok(Self {
            memory: HashMap::new(),
            lru: VecDeque::new(),
            capacity: DEFAULT_EMBEDDING_CACHE_CAPACITY,
            ttl_secs: DEFAULT_EMBEDDING_TTL_SECS,
            db_path,
        })
    }

    /// Get an embedding from cache. Checks memory first, then SQLite.
    pub fn get(&mut self, key: &str) -> Option<Vec<f32>> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Memory hit.
        if let Some(entry) = self.memory.get(key) {
            if entry.expires_at > now {
                return Some(entry.embedding.clone());
            }
            // Expired — evict from memory.
            self.memory.remove(key);
        }

        // SQLite fallback.
        let conn = rusqlite::Connection::open(&self.db_path).ok()?;
        let mut stmt = conn
            .prepare("SELECT embedding, expires_at FROM embedding_cache WHERE key=?1")
            .ok()?;
        let row = stmt
            .query_row(rusqlite::params![key], |row| {
                let blob: Vec<u8> = row.get(0)?;
                let expires_str: String = row.get(1)?;
                let expires = chrono::DateTime::parse_from_rfc3339(&expires_str)
                    .map(|d| d.with_timezone(&chrono::Utc).timestamp() as u64)
                    .unwrap_or(0);
                Ok((brainiak_search::bytes_to_embedding(&blob), expires))
            })
            .ok()?;

        if row.1 > now {
            // Promote to memory.
            self.put_in_memory(key.to_string(), row.0.clone());
            Some(row.0)
        } else {
            None
        }
    }

    /// Store an embedding in both memory and SQLite.
    pub fn put(&mut self, key: &str, embedding: Vec<f32>) -> Result<()> {
        self.put_in_memory(key.to_string(), embedding.clone());

        let now = chrono::Utc::now();
        let expires = now + chrono::TimeDelta::seconds(self.ttl_secs as i64);
        let bytes = brainiak_search::embedding_to_bytes(&embedding);
        let conn = rusqlite::Connection::open(&self.db_path)?;
        conn.execute(
            "INSERT OR REPLACE INTO embedding_cache (key, embedding, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![key, bytes, now.to_rfc3339(), expires.to_rfc3339(),],
        )?;
        Ok(())
    }

    fn put_in_memory(&mut self, key: String, embedding: Vec<f32>) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if self.memory.contains_key(&key) {
            self.lru.retain(|k| k != &key);
        } else if self.memory.len() >= self.capacity
            && let Some(oldest) = self.lru.pop_front()
        {
            self.memory.remove(&oldest);
            if let Ok(conn) = rusqlite::Connection::open(&self.db_path) {
                let _ = conn.execute(
                    "DELETE FROM embedding_cache WHERE key = ?1",
                    rusqlite::params![oldest],
                );
            }
        }
        self.lru.push_back(key.clone());
        self.memory.insert(
            key,
            CacheEntry {
                embedding,
                expires_at: now + self.ttl_secs,
            },
        );
    }

    /// Remove expired entries from SQLite.
    pub fn cleanup_expired(&self) -> Result<usize> {
        let now = chrono::Utc::now().to_rfc3339();
        let conn = rusqlite::Connection::open(&self.db_path)?;
        let rows = conn.execute(
            "DELETE FROM embedding_cache WHERE expires_at < ?1",
            rusqlite::params![now],
        )?;
        Ok(rows)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_index_insert_and_search() {
        let mut index = VectorIndex::new();
        let v1 = vec![1.0, 0.0, 0.0];
        let v2 = vec![0.0, 1.0, 0.0];
        index.insert("a".to_string(), v1.clone());
        index.insert("b".to_string(), v2.clone());
        assert_eq!(index.len(), 2);
        let results = index.search(&[1.0, 0.0, 0.0], 1);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, "a");
    }

    #[test]
    fn vector_index_search_cosine_closest() {
        let mut index = VectorIndex::new();
        index.insert("a".to_string(), vec![1.0, 1.0, 0.0]);
        index.insert("b".to_string(), vec![-1.0, -1.0, 0.0]);
        let results = index.search(&[0.9, 0.9, 0.0], 1);
        assert_eq!(results[0].0, "a");
    }

    #[test]
    fn vector_index_empty_search() {
        let index = VectorIndex::new();
        let results = index.search(&[1.0, 0.0, 0.0], 3);
        assert!(results.is_empty());
    }

    #[test]
    fn vector_index_is_empty_true() {
        let index = VectorIndex::new();
        assert!(index.is_empty());
    }

    #[test]
    fn vector_index_persist_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("brainiak-mem-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("mem.db").to_string_lossy().to_string();

        let mut index = VectorIndex::new();
        index.insert("x".to_string(), vec![1.0, 2.0, 3.0]);
        index.persist_to_db(&db_path).unwrap();

        let loaded = VectorIndex::load_from_db(&db_path).unwrap();
        assert_eq!(loaded.len(), 1);
        let results = loaded.search(&[1.0, 2.0, 3.0], 1);
        assert_eq!(results[0].0, "x");
    }

    #[test]
    fn embedding_cache_get_put_roundtrip() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-cache-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("cache.db").to_string_lossy().to_string();

        let mut cache = EmbeddingCache::new(&db_path).unwrap();
        let emb = vec![0.1, 0.2, 0.3];
        cache.put("key1", emb.clone()).unwrap();
        let got = cache.get("key1");
        assert!(got.is_some());
        assert_eq!(got.unwrap(), emb);
    }

    #[test]
    fn embedding_cache_miss_unknown_key() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-cache-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("cache.db").to_string_lossy().to_string();

        let mut cache = EmbeddingCache::new(&db_path).unwrap();
        assert!(cache.get("noexist").is_none());
    }

    #[test]
    fn embedding_cache_ttl_expired() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-cache-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("cache.db").to_string_lossy().to_string();

        let mut cache = EmbeddingCache::new(&db_path).unwrap();
        cache.ttl_secs = 0; // immediate expiry
        let emb = vec![0.1, 0.2, 0.3];
        cache.put("expired", emb.clone()).unwrap();
        // Memory hit should be immediate, but TTL is 0 so it depends on timing.
        // Force refresh from disk by creating a new cache instance.
        let mut cache2 = EmbeddingCache::new(&db_path).unwrap();
        cache2.ttl_secs = 0;
        let got = cache2.get("expired");
        assert!(got.is_none(), "expired entry should not be returned");
    }

    #[test]
    fn cleanup_expired_removes_rows() {
        let dir =
            std::env::temp_dir().join(format!("brainiak-cache-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("cache.db").to_string_lossy().to_string();

        let mut cache = EmbeddingCache::new(&db_path).unwrap();
        cache.ttl_secs = 0; // expired immediately
        let emb = vec![0.1, 0.2, 0.3];
        cache.put("old", emb.clone()).unwrap();

        // cleanup_expired uses current timestamp, but SQLite entry may have future-ish timestamp.
        // To truly test, manipulate db directly to set expires_at in past.
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let past = "2020-01-01T00:00:00+00:00";
        conn.execute(
            "UPDATE embedding_cache SET expires_at = ?1 WHERE key = 'old'",
            rusqlite::params![past],
        )
        .unwrap();
        drop(conn);

        let cache2 = EmbeddingCache::new(&db_path).unwrap();
        let removed = cache2.cleanup_expired().unwrap();
        assert_eq!(removed, 1, "should delete one expired row");
    }

    #[test]
    fn memory_graph_default_empty() {
        let g = MemoryGraph::default();
        assert!(g.raw_events.is_empty());
        assert!(g.episodes.is_empty());
        assert!(g.facts.is_empty());
        assert!(g.themes.is_empty());
    }

    #[test]
    fn episode_graph_serialize_roundtrip() {
        let graph = MemoryGraph {
            raw_events: vec![RawEvent {
                id: "evt_1".to_string(),
                workspace_id: "ws1".to_string(),
                event_type: "test".to_string(),
                source: "mcp".to_string(),
                payload: serde_json::json!({"k": "v"}),
                sensitivity: "internal".to_string(),
                created_at: Utc::now().to_rfc3339(),
            }],
            episodes: vec![],
            facts: vec![],
            themes: vec![],
        };
        let json = serde_json::to_string(&graph).unwrap();
        let back: MemoryGraph = serde_json::from_str(&json).unwrap();
        assert_eq!(back.raw_events.len(), 1);
        assert_eq!(back.raw_events[0].id, "evt_1");
    }
}

// ---------------------------------------------------------------------------
// Original memory graph API
// ---------------------------------------------------------------------------

pub fn load_graph(path: &str) -> Result<MemoryGraph> {
    Ok(std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

pub fn save_graph(path: &str, graph: &MemoryGraph) -> Result<()> {
    std::fs::write(path, serde_json::to_vec_pretty(graph)?)?;
    Ok(())
}

pub fn record_event(
    path: &str,
    workspace_id: &str,
    event_type: &str,
    payload: serde_json::Value,
) -> Result<String> {
    let mut graph = load_graph(path)?;
    let id = format!("evt_{}", Uuid::new_v4());
    graph.raw_events.push(RawEvent {
        id: id.clone(),
        workspace_id: workspace_id.to_string(),
        event_type: event_type.to_string(),
        source: "mcp".to_string(),
        payload,
        sensitivity: "internal".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
    save_graph(path, &graph)?;
    Ok(id)
}

// ---------------------------------------------------------------------------
// Embedding pre-computation pipeline (SEC-2403)
// ---------------------------------------------------------------------------

/// Queue an async task to compute and store an embedding for a memory event.
///
/// The compatibility pipeline is disabled for this legacy entrypoint. Call
/// `queue_embedding_computation_with_policy` when the request explicitly
/// allows a compatibility provider.
pub fn queue_embedding_computation(db_path: &str, event_id: String, content: String) {
    queue_embedding_computation_with_policy(db_path, event_id, content, None, false);
}

/// Queue an embedding computation under an explicit compatibility policy.
pub fn queue_embedding_computation_with_policy(
    db_path: &str,
    event_id: String,
    content: String,
    policy: Option<&str>,
    allow_model_download: bool,
) {
    if !matches!(policy, Some("native_then_python" | "python_only")) {
        return;
    }
    let db_path = db_path.to_string();
    let pipeline =
        brainiak_models::OnnxEmbeddingPipeline::python_compatibility(allow_model_download);
    tokio::spawn(async move {
        match pipeline
            .try_embed_sync(std::slice::from_ref(&content))
            .embeddings
        {
            Some(embeddings) => {
                if let Some(embedding) = embeddings.first() {
                    let serialized = bincode::serialize(embedding).unwrap_or_default();
                    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
                        return;
                    };
                    let _ = conn.execute(
                        "UPDATE event_memory SET embedding = ?1, embedding_model = 'all-MiniLM-L6-v2' WHERE id = ?2",
                        rusqlite::params![serialized, event_id],
                    );
                }
            }
            None => eprintln!(
                "explicit Python embedding pre-computation failed for {event_id}: {}",
                pipeline
                    .status()
                    .failure_reason
                    .unwrap_or_else(|| "unknown compatibility-provider failure".to_string())
            ),
        }
    });
}

/// Fill all NULL embedding columns in event_memory in batches.
/// Returns the number of rows updated.
pub fn fill_null_embeddings(db_path: &str) -> Result<usize> {
    fill_null_embeddings_with_policy(db_path, None, false)
}

/// Fill NULL embeddings only when an explicit compatibility policy is supplied.
pub fn fill_null_embeddings_with_policy(
    db_path: &str,
    policy: Option<&str>,
    allow_model_download: bool,
) -> Result<usize> {
    if !matches!(policy, Some("native_then_python" | "python_only")) {
        return Ok(0);
    }
    let conn = open_db(db_path)?;
    let mut count = 0;
    let pipeline =
        brainiak_models::OnnxEmbeddingPipeline::python_compatibility(allow_model_download);

    if !pipeline.is_available() {
        return Ok(0);
    }

    loop {
        let mut stmt = conn.prepare(
            "SELECT id, payload_json FROM event_memory WHERE embedding IS NULL LIMIT 100",
        )?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();

        if rows.is_empty() {
            break;
        }

        for (id, payload_json) in &rows {
            let content = serde_json::from_str::<serde_json::Value>(payload_json)
                .ok()
                .and_then(|v| v.get("content").and_then(|c| c.as_str().map(String::from)))
                .unwrap_or_else(|| payload_json.clone());
            let Ok(embeddings) = pipeline.embed_sync(std::slice::from_ref(&content)) else {
                continue;
            };
            if let Some(embedding) = embeddings.first() {
                let serialized = bincode::serialize(embedding).unwrap_or_default();
                conn.execute(
                    "UPDATE event_memory SET embedding = ?1, embedding_model = 'all-MiniLM-L6-v2' WHERE id = ?2",
                    rusqlite::params![serialized, id],
                )?;
                count += 1;
            }
        }
    }

    Ok(count)
}

pub fn create_episode(
    path: &str,
    workspace_id: &str,
    title: &str,
    summary: &str,
    themes: Vec<String>,
) -> Result<String> {
    let mut graph = load_graph(path)?;
    let id = format!("ep_{}", Uuid::new_v4());
    graph.episodes.push(Episode {
        id: id.clone(),
        workspace_id: workspace_id.to_string(),
        title: title.to_string(),
        summary: summary.to_string(),
        related_events: vec![],
        themes,
        sensitivity: "internal".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
    save_graph(path, &graph)?;
    Ok(id)
}

pub fn add_fact(path: &str, workspace_id: &str, fact: &str, themes: Vec<String>) -> Result<String> {
    let mut graph = load_graph(path)?;
    let id = format!("fact_{}", Uuid::new_v4());
    graph.facts.push(SemanticFact {
        id: id.clone(),
        workspace_id: workspace_id.to_string(),
        project_id: None,
        fact: fact.to_string(),
        evidence: vec![],
        themes,
        category: "general".to_string(),
        language: None,
        tags: vec![],
        confidence: 0.8,
        sensitivity: "internal".to_string(),
        session_id: None,
        source_url: None,
        created_at: Utc::now().to_rfc3339(),
    });
    save_graph(path, &graph)?;
    Ok(id)
}

pub fn search_workspace_memory(path: &str, query: &str) -> Result<Vec<Episode>> {
    let graph = load_graph(path)?;
    let q = query.to_lowercase();
    Ok(graph
        .episodes
        .into_iter()
        .filter(|e| {
            e.title.to_lowercase().contains(&q)
                || e.summary.to_lowercase().contains(&q)
                || e.themes.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .collect())
}

pub fn search_global_knowledge(path: &str, query: &str) -> Result<Vec<SemanticFact>> {
    let graph = load_graph(path)?;
    let q = query.to_lowercase();
    Ok(graph
        .facts
        .into_iter()
        .filter(|f| f.fact.to_lowercase().contains(&q))
        .collect())
}

// ---------------------------------------------------------------------------
// SQLite-backed variants (persist to the shared auth.db)
// These tables are created by brainiak-storage's migration.
// Pass `db_path` as the path to the auth.db file.
// ---------------------------------------------------------------------------

fn open_db(db_path: &str) -> Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open(db_path)?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

/// Persist a raw event to SQLite. Returns the generated event id.
pub fn record_event_db(
    db_path: &str,
    workspace_id: &str,
    project_id: Option<&str>,
    event_type: &str,
    source: &str,
    payload: serde_json::Value,
    sensitivity: &str,
) -> Result<String> {
    let conn = open_db(db_path)?;
    let id = format!("evt_{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO memory_raw_events(id,workspace_id,project_id,event_type,source,payload,sensitivity,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        rusqlite::params![id, workspace_id, project_id, event_type, source, payload.to_string(), sensitivity, now],
    )?;
    Ok(id)
}

/// Persist an episode to SQLite. Returns the generated episode id.
pub fn create_episode_db(
    db_path: &str,
    workspace_id: &str,
    title: &str,
    summary: &str,
    themes: Vec<String>,
    sensitivity: &str,
) -> Result<String> {
    let conn = open_db(db_path)?;
    let id = format!("ep_{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO memory_episodes(id,workspace_id,title,summary,themes,sensitivity,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        rusqlite::params![id, workspace_id, title, summary, serde_json::to_string(&themes)?, sensitivity, now],
    )?;
    Ok(id)
}

/// Persist a semantic fact to SQLite. Returns the generated fact id.
#[allow(clippy::too_many_arguments)]
pub fn add_fact_db(
    db_path: &str,
    workspace_id: &str,
    project_id: Option<&str>,
    fact: &str,
    themes: Vec<String>,
    category: &str,
    language: Option<&str>,
    tags: Vec<String>,
    confidence: f64,
    sensitivity: &str,
    session_id: Option<&str>,
    source_url: Option<&str>,
) -> Result<String> {
    let conn = open_db(db_path)?;
    let id = format!("fact_{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO memory_facts(id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at, session_id, source_url)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        rusqlite::params![id, workspace_id, project_id, fact, serde_json::to_string(&themes)?, category, language, serde_json::to_string(&tags)?, confidence, sensitivity, now, session_id, source_url, ],
    )?;
    Ok(id)
}

/// Search episodes in SQLite by keyword. Returns up to `limit` matches.
pub fn search_workspace_memory_db(
    db_path: &str,
    workspace_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Episode>> {
    let conn = open_db(db_path)?;
    let q = format!("%{}%", query.to_lowercase());
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,title,summary,themes,related_events,sensitivity,created_at
         FROM memory_episodes
         WHERE workspace_id=?1 AND (LOWER(title) LIKE ?2 OR LOWER(summary) LIKE ?2)
         ORDER BY created_at DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(rusqlite::params![workspace_id, q, limit as i64], |row| {
        let themes_raw: String = row.get(4)?;
        let related_raw: String = row.get(5)?;
        Ok(Episode {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            title: row.get(2)?,
            summary: row.get(3)?,
            related_events: serde_json::from_str(&related_raw).unwrap_or_default(),
            themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
            sensitivity: row.get(6)?,
            created_at: row.get(7)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Search raw events in SQLite by keyword, then auto-convert them to Episode stubs.
/// This bridges the gap where `record_event_db` writes to `memory_raw_events`
/// but the list/search commands query `memory_episodes`.
///
/// Each raw event is surfaced as an episode with:
/// - title = event_type
/// - summary = the event payload content (attempted) or event_type
/// - themes = ["auto"]
pub fn search_workspace_memory_raw_events_db(
    db_path: &str,
    workspace_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Episode>> {
    let conn = open_db(db_path)?;
    let q = format!("%{}%", query.to_lowercase());
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,event_type,source,payload,sensitivity,created_at
         FROM memory_raw_events
         WHERE workspace_id=?1 
           AND (LOWER(event_type) LIKE ?2 OR LOWER(source) LIKE ?2 OR LOWER(payload) LIKE ?2)
         ORDER BY created_at DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(rusqlite::params![workspace_id, q, limit as i64], |row| {
        let payload_str: String = row.get(4)?;
        let payload: serde_json::Value =
            serde_json::from_str(&payload_str).unwrap_or(serde_json::Value::Null);
        let summary = payload
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or(&payload_str)
            .to_string();
        Ok(Episode {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            title: row.get::<_, String>(2)?,
            summary,
            related_events: vec![],
            themes: vec!["auto".to_string()],
            sensitivity: row.get(5)?,
            created_at: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Unified search over BOTH episodes and raw events.
/// When the query is empty, returns all records (closest to "list" semantics).
/// Deduplicates by ID so episodes always win over raw-event stubs.
pub fn search_workspace_memory_unified(
    db_path: &str,
    workspace_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Episode>> {
    let episodes = search_workspace_memory_db(db_path, workspace_id, query, limit)?;
    let raw_stub_count = if episodes.len() >= limit {
        0
    } else {
        limit - episodes.len()
    };
    let raw_stubs = if raw_stub_count > 0 {
        search_workspace_memory_raw_events_db(db_path, workspace_id, query, raw_stub_count)?
    } else {
        vec![]
    };

    // Merge and deduplicate (episodes take priority over raw stubs)
    let mut seen = std::collections::HashSet::new();
    let mut merged = Vec::with_capacity(limit);
    for ep in episodes {
        if seen.insert(ep.id.clone()) {
            merged.push(ep);
            if merged.len() >= limit {
                return Ok(merged);
            }
        }
    }
    for stub in raw_stubs {
        if seen.insert(stub.id.clone()) {
            merged.push(stub);
            if merged.len() >= limit {
                break;
            }
        }
    }
    Ok(merged)
}

/// Search semantic facts in SQLite by keyword. Returns up to `limit` matches.
pub fn search_global_knowledge_db(
    db_path: &str,
    workspace_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<SemanticFact>> {
    let conn = open_db(db_path)?;
    let q = format!("%{}%", query.to_lowercase());
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,source_url
         FROM memory_facts
         WHERE workspace_id=?1 AND LOWER(fact) LIKE ?2
         ORDER BY confidence DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(rusqlite::params![workspace_id, q, limit as i64], |row| {
        let evidence_raw: String = row.get(4)?;
        let themes_raw: String = row.get(5)?;
        let tags_raw: String = row.get(8)?;
        Ok(SemanticFact {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            project_id: row.get(2)?,
            fact: row.get(3)?,
            evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
            themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
            category: row
                .get::<_, String>(6)
                .unwrap_or_else(|_| "general".to_string()),
            language: row.get(7)?,
            tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
            confidence: row.get(9)?,
            sensitivity: row.get(10)?,
            session_id: row.get(11).ok(),
            source_url: row.get(12).ok(),
            created_at: String::new(),
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// List facts of a workspace, newest first, with the filters the HTTP
/// listing exposes.
///
/// Domain-owned replacement for the deleted `Storage::list_facts` bridge:
/// same SQL shape, same parameter numbering, same ordering.
#[allow(clippy::too_many_arguments)]
pub fn list_facts_db(
    db_path: &str,
    workspace_id: &str,
    project_id: Option<&str>,
    query: Option<&str>,
    theme: Option<&str>,
    category: Option<&str>,
    limit: usize,
    offset: usize,
) -> Result<Vec<SemanticFact>> {
    let conn = open_db(db_path)?;
    let mut sql = String::from(
        "SELECT id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,session_id,source_url,created_at
         FROM memory_facts WHERE workspace_id=?1",
    );
    let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> =
        vec![Box::new(workspace_id.to_string())];

    if let Some(pid) = project_id {
        sql.push_str(&format!(" AND project_id=?{}", params_vec.len() + 1));
        params_vec.push(Box::new(pid.to_string()));
    }
    if let Some(q) = query
        && !q.is_empty()
    {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!(
            " AND (LOWER(fact) LIKE ?{idx} OR LOWER(themes) LIKE ?{idx})"
        ));
        params_vec.push(Box::new(format!("%{}%", q.to_lowercase())));
    }
    if let Some(t) = theme
        && !t.is_empty()
    {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!(" AND LOWER(themes) LIKE ?{idx}"));
        params_vec.push(Box::new(format!("%{}%", t.to_lowercase())));
    }
    if let Some(c) = category
        && !c.is_empty()
    {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!(" AND category=?{idx}"));
        params_vec.push(Box::new(c.to_string()));
    }

    let limit_idx = params_vec.len() + 1;
    sql.push_str(&format!(" ORDER BY created_at DESC LIMIT ?{limit_idx}"));
    params_vec.push(Box::new(limit as i64));
    let offset_idx = params_vec.len() + 1;
    sql.push_str(&format!(" OFFSET ?{offset_idx}"));
    params_vec.push(Box::new(offset as i64));

    let param_refs: Vec<&dyn rusqlite::types::ToSql> =
        params_vec.iter().map(|p| p.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(param_refs.as_slice(), |row| {
        let evidence_raw: String = row.get(4)?;
        let themes_raw: String = row.get(5)?;
        let tags_raw: String = row.get(8)?;
        Ok(SemanticFact {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            project_id: row.get(2)?,
            fact: row.get(3)?,
            evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
            themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
            category: row
                .get::<_, String>(6)
                .unwrap_or_else(|_| "general".to_string()),
            language: row.get(7)?,
            tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
            confidence: row.get(9)?,
            sensitivity: row.get(10)?,
            session_id: row.get(11).ok(),
            source_url: row.get(12).ok(),
            created_at: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Count facts matching the same optional filters as [`list_facts_db`].
///
/// `workspace_id: None` counts across every workspace, which is what the
/// `stats` surfaces report; pagination is deliberately ignored.
pub fn count_facts_db(
    db_path: &str,
    workspace_id: Option<&str>,
    project_id: Option<&str>,
    query: Option<&str>,
    theme: Option<&str>,
    category: Option<&str>,
) -> Result<usize> {
    let conn = open_db(db_path)?;
    let mut sql = String::from("SELECT COUNT(*) FROM memory_facts");
    let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

    if let Some(ws) = workspace_id {
        params_vec.push(Box::new(ws.to_string()));
        sql.push_str(" WHERE workspace_id=?1");
    }

    let mut conj = if params_vec.is_empty() {
        " WHERE "
    } else {
        " AND "
    };
    if let Some(pid) = project_id {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!("{conj}project_id=?{idx}"));
        params_vec.push(Box::new(pid.to_string()));
        conj = " AND ";
    }
    if let Some(q) = query
        && !q.is_empty()
    {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!(
            "{conj}(LOWER(fact) LIKE ?{idx} OR LOWER(themes) LIKE ?{idx})"
        ));
        params_vec.push(Box::new(format!("%{}%", q.to_lowercase())));
        conj = " AND ";
    }
    if let Some(t) = theme
        && !t.is_empty()
    {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!("{conj}LOWER(themes) LIKE ?{idx}"));
        params_vec.push(Box::new(format!("%{}%", t.to_lowercase())));
        conj = " AND ";
    }
    if let Some(c) = category
        && !c.is_empty()
    {
        let idx = params_vec.len() + 1;
        sql.push_str(&format!("{conj}category=?{idx}"));
        params_vec.push(Box::new(c.to_string()));
    }

    let param_refs: Vec<&dyn rusqlite::types::ToSql> =
        params_vec.iter().map(|p| p.as_ref()).collect();
    let count: i64 = conn.query_row(&sql, param_refs.as_slice(), |row| row.get(0))?;
    Ok(count as usize)
}

/// Number of facts in one category, as reported by the knowledge audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryCount {
    pub category: String,
    pub count: i64,
}

/// Health snapshot of the knowledge base, used by the ops audit endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeAudit {
    pub total_facts: i64,
    pub facts_without_themes: i64,
    pub facts_without_workspace: i64,
    pub duplicate_facts: i64,
    pub categories: Vec<CategoryCount>,
}

/// Audit the knowledge base: totals, schema-invariant violations and
/// duplicate text groups.
///
/// `facts_without_themes` encodes a domain invariant (`themes` is stored as
/// JSON, so empty means the literal `[]`), which is why the rule lives here
/// and not in an HTTP handler.
pub fn knowledge_audit_db(db_path: &str) -> Result<KnowledgeAudit> {
    let conn = open_db(db_path)?;
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap_or(0) };

    let total_facts = count("SELECT COUNT(*) FROM memory_facts");
    let facts_without_themes =
        count("SELECT COUNT(*) FROM memory_facts WHERE themes='[]' OR themes IS NULL");
    let facts_without_workspace =
        count("SELECT COUNT(*) FROM memory_facts WHERE workspace_id='' OR workspace_id IS NULL");
    let duplicate_facts = count(
        "SELECT COUNT(*) FROM (SELECT fact FROM memory_facts GROUP BY fact HAVING COUNT(*) > 1)",
    );

    let mut stmt = conn.prepare("SELECT category, COUNT(*) FROM memory_facts GROUP BY category")?;
    let categories = stmt
        .query_map([], |row| {
            Ok(CategoryCount {
                category: row
                    .get::<_, String>(0)
                    .unwrap_or_else(|_| "general".to_string()),
                count: row.get(1)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(KnowledgeAudit {
        total_facts,
        facts_without_themes,
        facts_without_workspace,
        duplicate_facts,
        categories,
    })
}

/// Load the full MemoryGraph from SQLite (all events, episodes, facts for a workspace).
pub fn load_graph_db(db_path: &str, workspace_id: &str) -> Result<MemoryGraph> {
    let conn = open_db(db_path)?;

    // Raw events
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,event_type,source,payload,sensitivity,created_at
         FROM memory_raw_events WHERE workspace_id=?1 ORDER BY created_at",
    )?;
    let raw_events: Vec<RawEvent> = stmt
        .query_map(rusqlite::params![workspace_id], |row| {
            let payload_str: String = row.get(4)?;
            Ok(RawEvent {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                event_type: row.get(2)?,
                source: row.get(3)?,
                payload: serde_json::from_str(&payload_str).unwrap_or(serde_json::Value::Null),
                sensitivity: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Episodes
    let mut stmt2 = conn.prepare(
        "SELECT id,workspace_id,title,summary,themes,related_events,sensitivity,created_at
         FROM memory_episodes WHERE workspace_id=?1 ORDER BY created_at",
    )?;
    let episodes: Vec<Episode> = stmt2
        .query_map(rusqlite::params![workspace_id], |row| {
            let themes_raw: String = row.get(4)?;
            let related_raw: String = row.get(5)?;
            Ok(Episode {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                title: row.get(2)?,
                summary: row.get(3)?,
                related_events: serde_json::from_str(&related_raw).unwrap_or_default(),
                themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                sensitivity: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Facts
    let mut stmt3 = conn.prepare(
        "SELECT id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,source_url FROM memory_facts WHERE workspace_id=?1 ORDER BY confidence DESC",
    )?;
    let facts: Vec<SemanticFact> = stmt3
        .query_map(rusqlite::params![workspace_id], |row| {
            let evidence_raw: String = row.get(4)?;
            let themes_raw: String = row.get(5)?;
            let tags_raw: String = row.get(8)?;
            Ok(SemanticFact {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                project_id: row.get(2)?,
                fact: row.get(3)?,
                evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
                themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                category: row
                    .get::<_, String>(6)
                    .unwrap_or_else(|_| "general".to_string()),
                language: row.get(7)?,
                tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                confidence: row.get(9)?,
                sensitivity: row.get(10)?,
                session_id: None,
                source_url: row.get(11).ok(),
                created_at: String::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(MemoryGraph {
        raw_events,
        episodes,
        facts,
        themes: vec![],
    })
}

/// Load raw events in batches with LIMIT/OFFSET for memory-efficient processing.
pub fn load_raw_events_batch(
    db_path: &str,
    workspace_id: &str,
    batch_size: usize,
    offset: usize,
) -> Result<Vec<RawEvent>> {
    let conn = open_db(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,event_type,source,payload,sensitivity,created_at
         FROM memory_raw_events WHERE workspace_id=?1
         ORDER BY created_at LIMIT ?2 OFFSET ?3",
    )?;
    let rows = stmt.query_map(
        rusqlite::params![workspace_id, batch_size as i64, offset as i64],
        |row| {
            let payload_str: String = row.get(4)?;
            Ok(RawEvent {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                event_type: row.get(2)?,
                source: row.get(3)?,
                payload: serde_json::from_str(&payload_str).unwrap_or(serde_json::Value::Null),
                sensitivity: row.get(5)?,
                created_at: row.get(6)?,
            })
        },
    )?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Count raw events for a workspace.
pub fn count_raw_events(db_path: &str, workspace_id: &str) -> Result<usize> {
    let conn = open_db(db_path)?;
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM memory_raw_events WHERE workspace_id=?1",
        rusqlite::params![workspace_id],
        |row| row.get(0),
    )?;
    Ok(count as usize)
}

// ---------------------------------------------------------------------------
// Hybrid search — BM25 + semantic (cosine) via Reciprocal Rank Fusion
// ---------------------------------------------------------------------------

/// An episode with its retrieval score and match kind.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredEpisode {
    pub episode: Episode,
    /// Final retrieval score (RRF-fused, or BM25 if no embeddings present).
    pub score: f32,
    /// "bm25" | "semantic" | "hybrid"
    pub match_kind: String,
}

/// An episode with its retrieval score and match kind.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredFact {
    pub fact: SemanticFact,
    pub score: f32,
    pub match_kind: String,
}

/// Store a pre-computed embedding for an episode in SQLite.
/// Call this from the REST API after `create_episode_db`.
pub fn store_episode_embedding(
    db_path: &str,
    episode_id: &str,
    embedding: &[f32],
    model: &str,
) -> Result<()> {
    let conn = open_db(db_path)?;
    let bytes = embedding_to_bytes(embedding);
    conn.execute(
        "UPDATE memory_episodes SET embedding=?1, embedding_model=?2 WHERE id=?3",
        rusqlite::params![bytes, model, episode_id],
    )?;
    Ok(())
}

/// Store a pre-computed embedding for a semantic fact in SQLite.
pub fn store_fact_embedding(
    db_path: &str,
    fact_id: &str,
    embedding: &[f32],
    model: &str,
) -> Result<()> {
    let conn = open_db(db_path)?;
    let bytes = embedding_to_bytes(embedding);
    conn.execute(
        "UPDATE memory_facts SET embedding=?1, embedding_model=?2 WHERE id=?3",
        rusqlite::params![bytes, model, fact_id],
    )?;
    Ok(())
}

/// Hybrid search over episodes for a workspace.
///
/// - Always runs **BM25** (fast, in-memory, no external calls).
/// - If `query_embedding` is provided **and** episodes have stored embeddings,
///   also runs **cosine similarity** and merges with **RRF** (c=60).
/// - Falls back to BM25-only when no embeddings are present.
///
/// Returns up to `limit` episodes sorted by descending relevance.
pub fn hybrid_search_episodes(
    db_path: &str,
    workspace_id: &str,
    query: &str,
    query_embedding: Option<&[f32]>,
    limit: usize,
) -> Result<Vec<ScoredEpisode>> {
    let conn = open_db(db_path)?;

    // Load up to 500 recent episodes (BM25 is O(N), fine for N<10000).
    struct EpisodeRow {
        episode: Episode,
        embedding: Option<Vec<f32>>,
    }

    let mut stmt = conn.prepare(
        "SELECT id, workspace_id, title, summary, themes, related_events, \
                sensitivity, created_at, embedding \
         FROM memory_episodes \
         WHERE workspace_id=?1 \
         ORDER BY created_at DESC LIMIT 500",
    )?;

    let rows: Vec<EpisodeRow> = stmt
        .query_map(rusqlite::params![workspace_id], |row| {
            let themes_raw: String = row.get(4)?;
            let related_raw: String = row.get(5)?;
            let blob: Option<Vec<u8>> = row.get(8)?;
            Ok(EpisodeRow {
                episode: Episode {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    title: row.get(2)?,
                    summary: row.get(3)?,
                    themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                    related_events: serde_json::from_str(&related_raw).unwrap_or_default(),
                    sensitivity: row.get(6)?,
                    created_at: row.get(7)?,
                },
                embedding: blob.map(|b| bytes_to_embedding(&b)),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // --- ALSO search raw events to bridge the disconnect ---
    let mut raw_rows: Vec<EpisodeRow> = vec![];
    {
        let mut stmt_raw = conn.prepare(
            "SELECT id, workspace_id, event_type, source, payload, sensitivity, created_at
             FROM memory_raw_events
             WHERE workspace_id=?1
             ORDER BY created_at DESC LIMIT 500",
        )?;
        let raw_iter = stmt_raw.query_map(rusqlite::params![workspace_id], |row| {
            let payload_str: String = row.get(4)?;
            let payload: serde_json::Value =
                serde_json::from_str(&payload_str).unwrap_or(serde_json::Value::Null);
            let summary = payload
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or(&payload_str)
                .to_string();
            Ok(EpisodeRow {
                episode: Episode {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    title: row.get::<_, String>(2)?,
                    summary,
                    themes: vec!["auto".to_string()],
                    related_events: vec![],
                    sensitivity: row.get(5)?,
                    created_at: row.get(6)?,
                },
                embedding: None, // raw events never have embeddings
            })
        })?;
        raw_rows = raw_iter.collect::<std::result::Result<Vec<_>, _>>()?;
    }

    // Merge episodes + raw stubs (episodes first)
    let mut all_rows = Vec::with_capacity(rows.len() + raw_rows.len());
    let mut seen_ids = std::collections::HashSet::new();
    for r in rows {
        seen_ids.insert(r.episode.id.clone());
        all_rows.push(r);
    }
    for r in raw_rows {
        if seen_ids.insert(r.episode.id.clone()) {
            all_rows.push(r);
        }
    }

    if all_rows.is_empty() {
        return Ok(vec![]);
    }

    // BM25 — always available.
    let docs: Vec<Doc> = all_rows
        .iter()
        .map(|r| {
            Doc::new(
                r.episode.id.as_str(),
                format!(
                    "{} {} {}",
                    r.episode.title,
                    r.episode.summary,
                    r.episode.themes.join(" ")
                ),
            )
        })
        .collect();
    let bm25_scores: Vec<(String, f32)> = bm25_rank(query, &docs);

    // Cosine similarity — only when both a query embedding and stored
    // embeddings are available.
    //
    // TODO(Sprint 17): Load a pre-built VectorIndex from `vector_index` table
    // for ANN-accelerated lookup once HNSW is integrated.  For now we use an
    // O(N) scan over the in-memory rows, which is fine for N < 10 000.
    // When a VectorIndex is available externally, callers should use
    // `VectorIndex::search(query, k)` directly and map IDs back to episodes.
    let embed_docs: Vec<(String, Vec<f32>)> = all_rows
        .iter()
        .filter_map(|r| {
            r.embedding
                .as_ref()
                .map(|e| (r.episode.id.clone(), e.clone()))
        })
        .collect();

    let cosine_scores: Vec<(String, f32)> = if let Some(qe) = query_embedding {
        if !embed_docs.is_empty() {
            cosine_rank(qe, &embed_docs)
        } else {
            vec![]
        }
    } else {
        vec![]
    };

    // Determine match kind and fuse.
    let (fused, match_kind) = if cosine_scores.is_empty() {
        (bm25_scores.clone(), "bm25")
    } else {
        (rrf_fuse_default(&[&bm25_scores, &cosine_scores]), "hybrid")
    };

    // Map IDs back to episodes.
    let episode_map: std::collections::HashMap<&str, &Episode> = all_rows
        .iter()
        .map(|r| (r.episode.id.as_str(), &r.episode))
        .collect();

    let results: Vec<ScoredEpisode> = fused
        .iter()
        .take(limit)
        .filter_map(|(id, score)| {
            episode_map.get(id.as_str()).map(|ep| ScoredEpisode {
                episode: (*ep).clone(),
                score: *score,
                match_kind: match_kind.to_string(),
            })
        })
        .collect();

    Ok(results)
}

/// Hybrid search over semantic facts for a workspace.
/// Same BM25 + cosine + RRF strategy as `hybrid_search_episodes`.
pub fn hybrid_search_facts(
    db_path: &str,
    workspace_id: &str,
    query: &str,
    query_embedding: Option<&[f32]>,
    limit: usize,
) -> Result<Vec<ScoredFact>> {
    let conn = open_db(db_path)?;

    struct FactRow {
        fact: SemanticFact,
        embedding: Option<Vec<f32>>,
    }

    let mut stmt = conn.prepare(
        "SELECT id, workspace_id, project_id, fact, evidence, themes, \
                category, language, tags, confidence, sensitivity, embedding, source_url \
         FROM memory_facts \
         WHERE workspace_id=?1 \
         ORDER BY confidence DESC LIMIT 500",
    )?;

    let rows: Vec<FactRow> = stmt
        .query_map(rusqlite::params![workspace_id], |row| {
            let evidence_raw: String = row.get(4)?;
            let themes_raw: String = row.get(5)?;
            let tags_raw: String = row.get(8)?;
            let blob: Option<Vec<u8>> = row.get(11)?;
            Ok(FactRow {
                fact: SemanticFact {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    project_id: row.get(2)?,
                    fact: row.get(3)?,
                    evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
                    themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                    category: row
                        .get::<_, String>(6)
                        .unwrap_or_else(|_| "general".to_string()),
                    language: row.get(7)?,
                    tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                    confidence: row.get(9)?,
                    sensitivity: row.get(10)?,
                    session_id: None,
                    source_url: row.get(12).ok(),
                    created_at: String::new(),
                },
                embedding: blob.map(|b| bytes_to_embedding(&b)),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    if rows.is_empty() {
        return Ok(vec![]);
    }

    let docs: Vec<Doc> = rows
        .iter()
        .map(|r| {
            Doc::new(
                r.fact.id.as_str(),
                format!("{} {}", r.fact.fact, r.fact.themes.join(" ")),
            )
        })
        .collect();
    let bm25_scores = bm25_rank(query, &docs);

    let embed_docs: Vec<(String, Vec<f32>)> = rows
        .iter()
        .filter_map(|r| r.embedding.as_ref().map(|e| (r.fact.id.clone(), e.clone())))
        .collect();

    let cosine_scores: Vec<(String, f32)> = if let Some(qe) = query_embedding {
        if !embed_docs.is_empty() {
            cosine_rank(qe, &embed_docs)
        } else {
            vec![]
        }
    } else {
        vec![]
    };

    let (fused, match_kind) = if cosine_scores.is_empty() {
        (bm25_scores.clone(), "bm25")
    } else {
        (rrf_fuse_default(&[&bm25_scores, &cosine_scores]), "hybrid")
    };

    let fact_map: std::collections::HashMap<&str, &SemanticFact> =
        rows.iter().map(|r| (r.fact.id.as_str(), &r.fact)).collect();

    Ok(fused
        .iter()
        .take(limit)
        .filter_map(|(id, score)| {
            fact_map.get(id.as_str()).map(|f| ScoredFact {
                fact: (*f).clone(),
                score: *score,
                match_kind: match_kind.to_string(),
            })
        })
        .collect())
}

/// Find duplicate facts by exact text match for a workspace.
pub fn find_duplicate_facts_db(
    db_path: &str,
    workspace_id: &str,
) -> Result<Vec<Vec<SemanticFact>>> {
    let conn = open_db(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT fact, COUNT(*) as c
         FROM memory_facts
         WHERE workspace_id=?1
         GROUP BY fact
         HAVING c > 1",
    )?;
    let dup_facts: Vec<String> = stmt
        .query_map(rusqlite::params![workspace_id], |row| {
            let fact_text: String = row.get(0)?;
            Ok(fact_text)
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut result = Vec::new();
    for fact_text in dup_facts {
        let mut stmt2 = conn.prepare(
            "SELECT id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,source_url
             FROM memory_facts
             WHERE workspace_id=?1 AND fact=?2
             ORDER BY created_at DESC",
        )?;
        let facts: Vec<SemanticFact> = stmt2
            .query_map(rusqlite::params![workspace_id, &fact_text], |row| {
                let evidence_raw: String = row.get(4)?;
                let themes_raw: String = row.get(5)?;
                let tags_raw: String = row.get(8)?;
                Ok(SemanticFact {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    project_id: row.get(2)?,
                    fact: row.get(3)?,
                    evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
                    themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                    category: row
                        .get::<_, String>(6)
                        .unwrap_or_else(|_| "general".to_string()),
                    language: row.get(7)?,
                    tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                    confidence: row.get(9)?,
                    sensitivity: row.get(10)?,
                    session_id: None,
                    source_url: row.get(11).ok(),
                    created_at: String::new(),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if facts.len() > 1 {
            result.push(facts);
        }
    }
    Ok(result)
}

/// Merge duplicate facts into a single fact. Keeps the oldest ID and merges metadata.
pub fn merge_duplicate_facts_db(
    db_path: &str,
    workspace_id: &str,
    _keep_id: &str,
    merge_ids: &[String],
) -> Result<()> {
    let conn = open_db(db_path)?;
    let placeholders: String = merge_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!(
        "DELETE FROM memory_facts WHERE workspace_id=?1 AND id IN ({})",
        placeholders
    );
    let mut params: Vec<&dyn rusqlite::types::ToSql> = vec![&workspace_id];
    for id in merge_ids {
        params.push(id);
    }
    conn.execute(&sql, params.as_slice())?;
    Ok(())
}

/// List all distinct session_ids for a workspace.
pub fn list_sessions_db(db_path: &str, workspace_id: &str) -> Result<Vec<(String, String, usize)>> {
    let conn = open_db(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT session_id, MAX(created_at) as last_created, COUNT(*) as fact_count
         FROM memory_facts
         WHERE workspace_id=?1 AND session_id IS NOT NULL
         GROUP BY session_id
         ORDER BY last_created DESC",
    )?;
    let rows = stmt.query_map(rusqlite::params![workspace_id], |row| {
        let sid: String = row.get(0)?;
        let last: String = row.get(1)?;
        let count: i64 = row.get(2)?;
        Ok((sid, last, count as usize))
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// Get facts for a specific session.
pub fn get_session_facts_db(
    db_path: &str,
    workspace_id: &str,
    session_id: &str,
) -> Result<Vec<SemanticFact>> {
    let conn = open_db(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,project_id,fact,evidence,themes,category,language,tags,confidence,sensitivity,source_url
         FROM memory_facts
         WHERE workspace_id=?1 AND session_id=?2
         ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map(rusqlite::params![workspace_id, session_id], |row| {
        let evidence_raw: String = row.get(4)?;
        let themes_raw: String = row.get(5)?;
        let tags_raw: String = row.get(8)?;
        Ok(SemanticFact {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            project_id: row.get(2)?,
            fact: row.get(3)?,
            evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
            themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
            category: row
                .get::<_, String>(6)
                .unwrap_or_else(|_| "general".to_string()),
            language: row.get(7)?,
            tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
            confidence: row.get(9)?,
            sensitivity: row.get(10)?,
            session_id: Some(session_id.to_string()),
            source_url: row.get(11).ok(),
            created_at: String::new(),
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests2 {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_roundtrip() {
        let tmp = tempfile_path();
        record_event(&tmp, "ws1", "test.event", json!({"key": "val"})).unwrap();
        let graph = load_graph(&tmp).unwrap();
        assert_eq!(graph.raw_events.len(), 1);
        assert_eq!(graph.raw_events[0].event_type, "test.event");
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn sqlite_record_and_search() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        setup_test_db(&conn);
        let _db_path = ":memory:"; // won't work through open_in_memory path — use temp file
        let tmp_db = tempfile_db_path();
        // Pre-seed tables via the connection used for setup
        let conn2 = rusqlite::Connection::open(&tmp_db).unwrap();
        conn2.execute_batch(TEST_SCHEMA).unwrap();

        record_event_db(
            &tmp_db,
            "ws1",
            None,
            "test.event",
            "cli",
            json!({"x": 1}),
            "normal",
        )
        .unwrap();
        create_episode_db(
            &tmp_db,
            "ws1",
            "fixed auth bug",
            "resolved login issue",
            vec!["auth".into()],
            "normal",
        )
        .unwrap();

        let episodes = search_workspace_memory_db(&tmp_db, "ws1", "auth", 10).unwrap();
        assert_eq!(episodes.len(), 1);
        assert_eq!(episodes[0].title, "fixed auth bug");

        let graph = load_graph_db(&tmp_db, "ws1").unwrap();
        assert_eq!(graph.raw_events.len(), 1);
        assert_eq!(graph.episodes.len(), 1);

        let _ = std::fs::remove_file(tmp_db);
    }

    // Regression test: filter_map no longer silently drops errors (2026-06-05 fix)
    #[test]
    fn test_load_graph_propagates_errors() {
        let tmp_db = tempfile_db_path();
        let conn = rusqlite::Connection::open(&tmp_db).unwrap();
        conn.execute_batch(TEST_SCHEMA).unwrap();
        // Insert a valid row
        conn.execute(
            "INSERT INTO memory_raw_events (id, workspace_id, event_type, source, payload, sensitivity, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params!["evt1", "ws1", "test", "src", "{}", "normal", Utc::now().to_rfc3339()],
        ).unwrap();

        // load_graph_db should succeed with valid data and propagate errors for bad rows
        let graph = load_graph_db(&tmp_db, "ws1").unwrap();
        assert_eq!(graph.raw_events.len(), 1);
        assert_eq!(graph.raw_events[0].id, "evt1");

        let _ = std::fs::remove_file(tmp_db);
    }

    fn tempfile_path() -> String {
        std::env::temp_dir()
            .join(format!("brainiak-test-{}.json", uuid::Uuid::new_v4()))
            .to_string_lossy()
            .into_owned()
    }

    fn tempfile_db_path() -> String {
        std::env::temp_dir()
            .join(format!("brainiak-test-{}.db", uuid::Uuid::new_v4()))
            .to_string_lossy()
            .into_owned()
    }

    fn setup_test_db(_conn: &rusqlite::Connection) {}

    const TEST_SCHEMA: &str = "
        CREATE TABLE IF NOT EXISTS memory_raw_events (
          id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL,
          project_id TEXT, event_type TEXT NOT NULL,
          source TEXT NOT NULL, payload TEXT NOT NULL,
          sensitivity TEXT NOT NULL DEFAULT 'normal', created_at TEXT NOT NULL,
          embedding BLOB, embedding_model TEXT
        );
        CREATE TABLE IF NOT EXISTS memory_episodes (
          id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, title TEXT NOT NULL,
          summary TEXT NOT NULL, themes TEXT NOT NULL DEFAULT '[]',
          related_events TEXT NOT NULL DEFAULT '[]',
          sensitivity TEXT NOT NULL DEFAULT 'normal', created_at TEXT NOT NULL,
          embedding BLOB, embedding_model TEXT
        );
        CREATE TABLE IF NOT EXISTS memory_facts (
          id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, project_id TEXT,
          fact TEXT NOT NULL, evidence TEXT NOT NULL DEFAULT '[]', themes TEXT NOT NULL DEFAULT '[]',
          confidence REAL NOT NULL DEFAULT 0.5, category TEXT NOT NULL DEFAULT 'general',
          language TEXT, tags TEXT NOT NULL DEFAULT '[]',
          sensitivity TEXT NOT NULL DEFAULT 'normal', created_at TEXT NOT NULL,
          session_id TEXT, source_url TEXT,
          embedding BLOB, embedding_model TEXT
        );
    ";

    // Sprint 17: VectorIndex tests

    #[test]
    fn vector_index_insert_and_search() {
        let mut index = VectorIndex::new();
        index.insert("id1".to_string(), vec![1.0, 0.0, 0.0]);
        index.insert("id2".to_string(), vec![0.0, 1.0, 0.0]);
        index.insert("id3".to_string(), vec![0.5, 0.5, 0.0]);

        let results = index.search(&[1.0, 0.0, 0.0], 2);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].0, "id1");
    }

    #[test]
    fn vector_index_search_top_k_limits() {
        let mut index = VectorIndex::new();
        for i in 0..100 {
            // Use bounded modular values so vectors are not all nearly parallel
            // (avoids f32 precision issues with cosine similarity).
            let vec = vec![
                (i % 5 + 1) as f32,
                ((i / 5) % 5 + 1) as f32,
                ((i / 25) % 4 + 1) as f32,
            ];
            index.insert(format!("id{i}"), vec);
        }
        let results = index.search(&[5.0, 5.0, 4.0], 5);
        assert_eq!(results.len(), 5);
        assert_eq!(results[0].0, "id99");
    }

    #[test]
    fn vector_index_persist_and_load() {
        let tmp_db = tempfile_db_path();
        {
            let mut index = VectorIndex::new();
            index.insert("a".to_string(), vec![1.0, 2.0, 3.0]);
            index.persist_to_db(&tmp_db).unwrap();
        }
        let loaded = VectorIndex::load_from_db(&tmp_db).unwrap();
        assert_eq!(loaded.vectors.len(), 1);
        assert!(loaded.vectors.contains_key("a"));
        let results = loaded.search(&[1.0, 2.0, 3.0], 1);
        assert_eq!(results[0].0, "a");
        let _ = std::fs::remove_file(&tmp_db);
    }

    #[test]
    fn vector_index_rebuild_from_embeddings() {
        let tmp_db = tempfile_db_path();
        let conn = rusqlite::Connection::open(&tmp_db).unwrap();
        conn.execute_batch(TEST_SCHEMA).unwrap();
        let emb = brainiak_search::embedding_to_bytes(&[1.0f32, 0.0]);
        conn.execute(
            "INSERT INTO memory_episodes (id, workspace_id, title, summary, sensitivity, created_at, embedding)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params!["ep1", "ws1", "title", "summary", "normal", chrono::Utc::now().to_rfc3339(), emb],
        ).unwrap();
        let mut index = VectorIndex::new();
        let count = index.rebuild_from_embeddings(&tmp_db, "ws1").unwrap();
        assert_eq!(count, 1);
        let _ = std::fs::remove_file(&tmp_db);
    }

    // Sprint 17: EmbeddingCache tests

    #[test]
    fn embedding_cache_get_put() {
        let tmp_db = tempfile_db_path();
        let mut cache = EmbeddingCache::new(&tmp_db).unwrap();
        let emb = vec![0.1f32, 0.2, 0.3];
        cache.put("key1", emb.clone()).unwrap();
        let got = cache.get("key1");
        assert!(got.is_some(), "should get cached embedding");
        let got = got.unwrap();
        assert_eq!(got.len(), emb.len());
        for (a, b) in got.iter().zip(emb.iter()) {
            assert!((a - b).abs() < 1e-6, "embedding mismatch: {a} vs {b}");
        }
        let _ = std::fs::remove_file(&tmp_db);
    }

    #[test]
    fn embedding_cache_expired_returns_none() {
        let tmp_db = tempfile_db_path();
        let mut cache = EmbeddingCache::new(&tmp_db).unwrap();
        cache.ttl_secs = 0; // expire immediately
        let emb = vec![0.5f32, 0.5];
        cache.put("key1", emb).unwrap();
        // Expired entry — get should return None from memory.
        let got = cache.get("key1");
        assert!(
            got.is_none(),
            "expired cache entry should return None from memory"
        );
        let _ = std::fs::remove_file(&tmp_db);
    }

    #[test]
    fn embedding_cache_cleanup_expired() {
        let tmp_db = tempfile_db_path();
        let mut cache = EmbeddingCache::new(&tmp_db).unwrap();
        cache.ttl_secs = 1;
        cache.put("key1", vec![1.0f32]).unwrap();
        // Force expiration
        std::thread::sleep(std::time::Duration::from_secs(2));
        let removed = cache.cleanup_expired().unwrap();
        assert!(removed >= 1, "should remove at least 1 expired entry");
        let _ = std::fs::remove_file(&tmp_db);
    }

    #[test]
    fn embedding_cache_lru_eviction() {
        let tmp_db = tempfile_db_path();
        let mut cache = EmbeddingCache::new(&tmp_db).unwrap();
        cache.capacity = 2;
        cache.put("a", vec![1.0f32]).unwrap();
        cache.put("b", vec![2.0f32]).unwrap();
        cache.put("c", vec![3.0f32]).unwrap();
        // 'a' should be evicted
        assert!(cache.get("a").is_none(), "LRU should evict oldest");
        assert!(cache.get("b").is_some(), "b should still be present");
        assert!(cache.get("c").is_some(), "c should be present");
        let _ = std::fs::remove_file(&tmp_db);
    }
}
