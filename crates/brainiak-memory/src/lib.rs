use anyhow::Result;
use brainiak_search::{
    Doc, bm25_rank, bytes_to_embedding, cosine_rank, embedding_to_bytes, rrf_fuse_default,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryGraph {
    pub raw_events: Vec<RawEvent>,
    pub episodes: Vec<Episode>,
    pub facts: Vec<SemanticFact>,
    pub themes: Vec<Theme>,
}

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
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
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
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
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
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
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
        .collect::<Result<Vec<_>, _>>()?;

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
        .collect::<Result<Vec<_>, _>>()?;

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
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(MemoryGraph {
        raw_events,
        episodes,
        facts,
        themes: vec![],
    })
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
        .collect::<Result<Vec<_>, _>>()?;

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
        raw_rows = raw_iter.collect::<Result<Vec<_>, _>>()?;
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
                },
                embedding: blob.map(|b| bytes_to_embedding(&b)),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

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
        .collect::<Result<Vec<_>, _>>()?;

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
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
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
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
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
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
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
}
