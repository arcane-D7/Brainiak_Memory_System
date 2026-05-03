use anyhow::Result;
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
    pub fact: String,
    pub evidence: Vec<String>,
    pub themes: Vec<String>,
    pub confidence: f32,
    pub sensitivity: String,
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

pub fn record_event(path: &str, workspace_id: &str, event_type: &str, payload: serde_json::Value) -> Result<String> {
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

pub fn create_episode(path: &str, workspace_id: &str, title: &str, summary: &str, themes: Vec<String>) -> Result<String> {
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
        fact: fact.to_string(),
        evidence: vec![],
        themes,
        confidence: 0.8,
        sensitivity: "internal".to_string(),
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
    event_type: &str,
    source: &str,
    payload: serde_json::Value,
    sensitivity: &str,
) -> Result<String> {
    let conn = open_db(db_path)?;
    let id = format!("evt_{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO memory_raw_events(id,workspace_id,event_type,source,payload,sensitivity,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        rusqlite::params![id, workspace_id, event_type, source, payload.to_string(), sensitivity, now],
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
pub fn add_fact_db(
    db_path: &str,
    workspace_id: &str,
    fact: &str,
    themes: Vec<String>,
    confidence: f64,
    sensitivity: &str,
) -> Result<String> {
    let conn = open_db(db_path)?;
    let id = format!("fact_{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO memory_facts(id,workspace_id,fact,themes,confidence,sensitivity,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        rusqlite::params![id, workspace_id, fact, serde_json::to_string(&themes)?, confidence, sensitivity, now],
    )?;
    Ok(id)
}

/// Search episodes in SQLite by keyword. Returns up to `limit` matches.
pub fn search_workspace_memory_db(db_path: &str, workspace_id: &str, query: &str, limit: usize) -> Result<Vec<Episode>> {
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
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// Search semantic facts in SQLite by keyword. Returns up to `limit` matches.
pub fn search_global_knowledge_db(db_path: &str, workspace_id: &str, query: &str, limit: usize) -> Result<Vec<SemanticFact>> {
    let conn = open_db(db_path)?;
    let q = format!("%{}%", query.to_lowercase());
    let mut stmt = conn.prepare(
        "SELECT id,workspace_id,fact,evidence,themes,confidence,sensitivity
         FROM memory_facts
         WHERE workspace_id=?1 AND LOWER(fact) LIKE ?2
         ORDER BY confidence DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(rusqlite::params![workspace_id, q, limit as i64], |row| {
        let evidence_raw: String = row.get(3)?;
        let themes_raw: String = row.get(4)?;
        Ok(SemanticFact {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            fact: row.get(2)?,
            evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
            themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
            confidence: row.get(5)?,
            sensitivity: row.get(6)?,
        })
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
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
        .filter_map(|r| r.ok())
        .collect();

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
        .filter_map(|r| r.ok())
        .collect();

    // Facts
    let mut stmt3 = conn.prepare(
        "SELECT id,workspace_id,fact,evidence,themes,confidence,sensitivity
         FROM memory_facts WHERE workspace_id=?1 ORDER BY confidence DESC",
    )?;
    let facts: Vec<SemanticFact> = stmt3
        .query_map(rusqlite::params![workspace_id], |row| {
            let evidence_raw: String = row.get(3)?;
            let themes_raw: String = row.get(4)?;
            Ok(SemanticFact {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                fact: row.get(2)?,
                evidence: serde_json::from_str(&evidence_raw).unwrap_or_default(),
                themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                confidence: row.get(5)?,
                sensitivity: row.get(6)?,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    Ok(MemoryGraph { raw_events, episodes, facts, themes: vec![] })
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
        let db_path = ":memory:"; // won't work through open_in_memory path — use temp file
        let tmp_db = tempfile_db_path();
        // Pre-seed tables via the connection used for setup
        let conn2 = rusqlite::Connection::open(&tmp_db).unwrap();
        conn2.execute_batch(TEST_SCHEMA).unwrap();

        record_event_db(&tmp_db, "ws1", "test.event", "cli", json!({"x": 1}), "normal").unwrap();
        create_episode_db(&tmp_db, "ws1", "fixed auth bug", "resolved login issue", vec!["auth".into()], "normal").unwrap();

        let episodes = search_workspace_memory_db(&tmp_db, "ws1", "auth", 10).unwrap();
        assert_eq!(episodes.len(), 1);
        assert_eq!(episodes[0].title, "fixed auth bug");

        let graph = load_graph_db(&tmp_db, "ws1").unwrap();
        assert_eq!(graph.raw_events.len(), 1);
        assert_eq!(graph.episodes.len(), 1);

        let _ = std::fs::remove_file(tmp_db);
    }

    fn tempfile_path() -> String {
        std::env::temp_dir().join(format!("brainiak-test-{}.json", uuid::Uuid::new_v4())).to_string_lossy().into_owned()
    }

    fn tempfile_db_path() -> String {
        std::env::temp_dir().join(format!("brainiak-test-{}.db", uuid::Uuid::new_v4())).to_string_lossy().into_owned()
    }

    fn setup_test_db(_conn: &rusqlite::Connection) {}

    const TEST_SCHEMA: &str = "
        CREATE TABLE IF NOT EXISTS memory_raw_events (
          id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, event_type TEXT NOT NULL,
          source TEXT NOT NULL, payload TEXT NOT NULL,
          sensitivity TEXT NOT NULL DEFAULT 'normal', created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS memory_episodes (
          id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, title TEXT NOT NULL,
          summary TEXT NOT NULL, themes TEXT NOT NULL DEFAULT '[]',
          related_events TEXT NOT NULL DEFAULT '[]',
          sensitivity TEXT NOT NULL DEFAULT 'normal', created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS memory_facts (
          id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, fact TEXT NOT NULL,
          evidence TEXT NOT NULL DEFAULT '[]', themes TEXT NOT NULL DEFAULT '[]',
          confidence REAL NOT NULL DEFAULT 0.5,
          sensitivity TEXT NOT NULL DEFAULT 'normal', created_at TEXT NOT NULL
        );
    ";
}
