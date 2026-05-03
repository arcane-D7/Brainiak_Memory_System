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
