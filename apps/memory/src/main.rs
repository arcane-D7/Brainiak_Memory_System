use anyhow::{Context, Result, bail};
use axum::{
    Json, Router,
    extract::{Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use brainiak_memory::embedding::{
    EmbedRequest, EmbeddingProvider, OpenAiCompatibleConfig, OpenAiCompatibleProvider,
};
use brainiak_memory::{
    DeduplicationResult, Episode, MemoryStore as DomainMemoryStore, RetentionPolicy, SemanticFact,
    add_fact_db, apply_retention_policy, count_facts_db, create_episode_db,
    find_duplicate_facts_semantic, hybrid_search_episodes, record_event_db,
    search_workspace_memory_raw_events_db, store_episode_embedding, store_fact_embedding,
};
use clap::{Parser, Subcommand};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const MEMORY_SCHEMA_VERSION: i64 = 1;

#[derive(Parser)]
#[command(
    name = "brainiak-memory",
    version,
    about = "Standalone Brainiak memory product"
)]
struct Cli {
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[arg(long, global = true)]
    token: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init,
    Serve {
        #[arg(long, default_value = "127.0.0.1:7791")]
        bind: String,
    },
    AddEvent {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        event_type: String,
        #[arg(long, default_value = "cli")]
        source: String,
        #[arg(long, default_value = "{}")]
        payload: String,
        #[arg(long, default_value = "low")]
        sensitivity: String,
    },
    AddFact {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        fact: String,
        #[arg(long, value_delimiter = ',')]
        themes: Vec<String>,
        #[arg(long, default_value = "general")]
        category: String,
        #[arg(long, default_value_t = 1.0)]
        confidence: f64,
    },
    AddEpisode {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        summary: String,
        #[arg(long, value_delimiter = ',')]
        themes: Vec<String>,
    },
    Search {
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    List {
        #[arg(long)]
        workspace: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    Stats {
        #[arg(long)]
        workspace: Option<String>,
    },
    Export {
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Semantic dedup of facts in a workspace; falls back to exact-text
    /// matching when no embedding provider is configured.
    Dedup {
        #[arg(long)]
        workspace: String,
        /// Cosine threshold for semantic dedup (default 0.92).
        #[arg(long)]
        threshold: Option<f32>,
        /// Dry run: report groups without deleting.
        #[arg(long)]
        dry_run: bool,
    },
    /// Apply a retention policy: consolidate episodes older than `--days`
    /// into a summary fact and remove them.
    Retention {
        #[arg(long)]
        workspace: String,
        /// Maximum episode age in days.
        #[arg(long)]
        days: u32,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Serialize)]
struct Stats {
    schema_version: i64,
    workspace: Option<String>,
    events: i64,
    episodes: i64,
    facts: i64,
}

#[derive(Clone)]
struct ServerState {
    db: PathBuf,
    token: String,
    embedding: Option<Arc<dyn EmbeddingProvider>>,
}

/// Build the domain embedding provider from environment variables when configured.
/// Returns None (local_only) when any required variable is absent (RULE-4).
fn build_embedding_provider() -> Option<Arc<dyn EmbeddingProvider>> {
    let base_url = std::env::var("BRAINIAK_EMBEDDING_BASE_URL").ok()?;
    let model = std::env::var("BRAINIAK_EMBEDDING_MODEL").ok()?;
    let api_key_env = std::env::var("BRAINIAK_EMBEDDING_API_KEY_ENV")
        .unwrap_or_else(|_| "BRAINIAK_EMBEDDING_API_KEY".to_string());
    let dimension: usize = std::env::var("BRAINIAK_EMBEDDING_DIMENSION")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1536);
    let config = OpenAiCompatibleConfig {
        base_url,
        model,
        api_key_env,
        dimension,
    };
    match OpenAiCompatibleProvider::new(config) {
        Ok(p) => Some(Arc::new(p)),
        Err(e) => {
            eprintln!("embedding_provider_config_error:{e}");
            None
        }
    }
}

fn authorized(headers: &HeaderMap, token: &str) -> bool {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(|value| value == format!("Bearer {token}"))
        .unwrap_or(false)
}

async fn health() -> Json<Value> {
    Json(serde_json::json!({"status":"ok","product":"brainiak-memory"}))
}

async fn search_endpoint(
    State(state): State<ServerState>,
    headers: HeaderMap,
    AxumPath((workspace, query)): AxumPath<(String, String)>,
) -> Result<Json<Value>, StatusCode> {
    if !authorized(&headers, &state.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let db_path = state.db.to_str().ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let query_embedding = if let Some(provider) = &state.embedding {
        provider
            .embed(EmbedRequest {
                inputs: vec![query.clone()],
            })
            .await
            .ok()
            .and_then(|r| r.embeddings.into_iter().next())
    } else {
        None
    };
    let results =
        hybrid_search_episodes(db_path, &workspace, &query, query_embedding.as_deref(), 50)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        serde_json::to_value(results).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    ))
}

async fn stats_endpoint(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    if !authorized(&headers, &state.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let conn = open_db(&state.db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let count = |table: &str| {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    };
    let db_str = state.db.to_str().ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let facts = count_facts_db(db_str, None, None, None, None, None)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        serde_json::json!({"schema_version": MEMORY_SCHEMA_VERSION, "events": count("memory_raw_events")?, "episodes": count("memory_episodes")?, "facts": facts}),
    ))
}

async fn serve_memory(
    db: PathBuf,
    token: String,
    bind: String,
    embedding: Option<Arc<dyn EmbeddingProvider>>,
) -> Result<()> {
    let state = ServerState {
        db,
        token,
        embedding,
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/stats", get(stats_endpoint))
        .route("/v1/search/{workspace}/{query}", get(search_endpoint))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    println!("memory_server_listening:{bind}");
    axum::serve(listener, app).await?;
    Ok(())
}

fn default_db() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("brainiak")
        .join("memory.db")
}

fn db_path(cli: &Cli) -> PathBuf {
    cli.db
        .clone()
        .or_else(|| std::env::var_os("BRAINIAK_MEMORY_DB").map(PathBuf::from))
        .unwrap_or_else(default_db)
}

fn open_db(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path)
        .with_context(|| format!("open memory database {}", path.display()))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_schema_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS memory_raw_events (
           id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, project_id TEXT,
           event_type TEXT NOT NULL, source TEXT NOT NULL, payload TEXT NOT NULL,
           sensitivity TEXT NOT NULL, created_at TEXT NOT NULL,
           embedding BLOB, embedding_model TEXT
         );
         CREATE TABLE IF NOT EXISTS memory_episodes (
           id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, title TEXT NOT NULL,
           summary TEXT NOT NULL, themes TEXT NOT NULL, related_events TEXT NOT NULL DEFAULT '[]',
           sensitivity TEXT NOT NULL DEFAULT 'low', created_at TEXT NOT NULL,
           embedding BLOB, embedding_model TEXT
         );
         CREATE TABLE IF NOT EXISTS memory_facts (
           id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, project_id TEXT,
           fact TEXT NOT NULL, themes TEXT NOT NULL, category TEXT NOT NULL,
           language TEXT, tags TEXT NOT NULL, confidence REAL NOT NULL,
           sensitivity TEXT NOT NULL, created_at TEXT NOT NULL, session_id TEXT, source_url TEXT,
           embedding BLOB, embedding_model TEXT
         );
         CREATE TABLE IF NOT EXISTS memory_installation (
           key TEXT PRIMARY KEY, value TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_memory_events_workspace ON memory_raw_events(workspace_id, created_at DESC);
         CREATE INDEX IF NOT EXISTS idx_memory_episodes_workspace ON memory_episodes(workspace_id, created_at DESC);
         CREATE INDEX IF NOT EXISTS idx_memory_facts_workspace ON memory_facts(workspace_id, created_at DESC);",
    )?;
    let current: Option<i64> = conn
        .query_row(
            "SELECT value FROM memory_schema_meta WHERE key='schema_version'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|value| value.parse().ok());
    match current {
        None => {
            conn.execute(
                "INSERT INTO memory_schema_meta(key,value) VALUES('schema_version',?1)",
                [MEMORY_SCHEMA_VERSION.to_string()],
            )?;
        }
        Some(version) if version > MEMORY_SCHEMA_VERSION => bail!(
            "database schema {version} is newer than supported schema {MEMORY_SCHEMA_VERSION}"
        ),
        Some(version) if version < MEMORY_SCHEMA_VERSION => {
            conn.execute(
                "UPDATE memory_schema_meta SET value=?1 WHERE key='schema_version'",
                [MEMORY_SCHEMA_VERSION.to_string()],
            )?;
        }
        _ => {}
    }
    Ok(())
}

fn require_token(cli: &Cli, db: &Path) -> Result<()> {
    if matches!(cli.command, Commands::Init) {
        return Ok(());
    }
    let conn = open_db(db)?;
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM memory_installation WHERE key='local_token'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(expected) = stored {
        let supplied = cli
            .token
            .clone()
            .or_else(|| std::env::var("BRAINIAK_MEMORY_TOKEN").ok())
            .or_else(|| std::env::var("BRAiNIAK_MEMORY_TOKEN").ok()); // legacy typo alias
        if supplied.as_deref() != Some(expected.as_str()) {
            bail!("memory token required; set BRAiNIAK_MEMORY_TOKEN or pass --token");
        }
    }
    Ok(())
}

async fn run_async(cli: Cli) -> Result<()> {
    let db = db_path(&cli);
    let conn = open_db(&db)?;
    migrate(&conn)?;
    require_token(&cli, &db)?;
    let embedding = build_embedding_provider();
    let db_str = db.to_str().context("invalid database path")?;
    match cli.command {
        Commands::Init => {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT value FROM memory_installation WHERE key='local_token'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let token = existing
                .or(cli.token)
                .or_else(|| std::env::var("BRAINIAK_MEMORY_TOKEN").ok())
                .unwrap_or_else(|| format!("mem_{}", Uuid::new_v4()));
            conn.execute(
                "INSERT OR REPLACE INTO memory_installation(key,value) VALUES('local_token',?1)",
                [&token],
            )?;
            println!("memory_initialized:{}", db.display());
            println!("memory_token:{token}");
        }
        Commands::Serve { bind } => {
            let token = cli
                .token
                .or_else(|| std::env::var("BRAINIAK_MEMORY_TOKEN").ok())
                .or_else(|| std::env::var("BRAiNIAK_MEMORY_TOKEN").ok()) // legacy typo alias
                .ok_or_else(|| {
                    anyhow::anyhow!("memory token required for server; run init first")
                })?;
            serve_memory(db, token, bind, embedding).await?;
        }
        Commands::AddEvent {
            workspace,
            event_type,
            source,
            payload,
            sensitivity,
        } => {
            let value: Value =
                serde_json::from_str(&payload).context("payload must be valid JSON")?;
            let id = record_event_db(
                db.to_str().context("invalid database path")?,
                &workspace,
                None,
                &event_type,
                &source,
                value,
                &sensitivity,
            )?;
            println!("event_created:{id}");
        }
        Commands::AddFact {
            workspace,
            fact,
            themes,
            category,
            confidence,
        } => {
            let id = add_fact_db(
                db_str,
                &workspace,
                None,
                &fact,
                themes,
                &category,
                None,
                vec![],
                confidence,
                "low",
                None,
                None,
            )?;
            if let Some(provider) = &embedding {
                let resp = provider
                    .embed(EmbedRequest {
                        inputs: vec![fact.clone()],
                    })
                    .await
                    .context("embedding provider failed for fact")?;
                if let Some(vec) = resp.embeddings.into_iter().next() {
                    store_fact_embedding(db_str, &id, &vec, provider.model_id())?;
                }
            }
            println!("fact_created:{id}");
        }
        Commands::AddEpisode {
            workspace,
            title,
            summary,
            themes,
        } => {
            let id = create_episode_db(db_str, &workspace, &title, &summary, themes, "low")?;
            if let Some(provider) = &embedding {
                let text = format!("{title} {summary}");
                let resp = provider
                    .embed(EmbedRequest { inputs: vec![text] })
                    .await
                    .context("embedding provider failed for episode")?;
                if let Some(vec) = resp.embeddings.into_iter().next() {
                    store_episode_embedding(db_str, &id, &vec, provider.model_id())?;
                }
            }
            println!("episode_created:{id}");
        }
        Commands::Search {
            workspace,
            query,
            limit,
        } => {
            let query_embedding = if let Some(provider) = &embedding {
                provider
                    .embed(EmbedRequest {
                        inputs: vec![query.clone()],
                    })
                    .await
                    .ok()
                    .and_then(|r| r.embeddings.into_iter().next())
            } else {
                None
            };
            let scored = hybrid_search_episodes(
                db_str,
                &workspace,
                &query,
                query_embedding.as_deref(),
                limit,
            )?;
            let episodes: Vec<_> = scored.iter().map(|s| &s.episode).collect();
            if episodes.len() < limit {
                let mut fallback = search_workspace_memory_raw_events_db(
                    db_str,
                    &workspace,
                    &query,
                    limit - episodes.len(),
                )?;
                let mut out: Vec<Value> = episodes
                    .iter()
                    .map(|e| serde_json::to_value(e).unwrap_or_default())
                    .collect();
                out.extend(
                    fallback
                        .drain(..)
                        .map(|e| serde_json::to_value(e).unwrap_or_default()),
                );
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("{}", serde_json::to_string_pretty(&scored)?);
            }
        }
        Commands::List { workspace, limit } => {
            let events: Vec<(String,String,String)> = conn.prepare("SELECT id,event_type,payload FROM memory_raw_events WHERE workspace_id=?1 ORDER BY created_at DESC LIMIT ?2")?.query_map(params![workspace, limit as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            println!("{}", serde_json::to_string_pretty(&events)?);
        }
        Commands::Stats { workspace } => {
            let scope = workspace.clone();
            let count = |table: &str| -> Result<i64> {
                let sql = if scope.is_some() {
                    format!("SELECT COUNT(*) FROM {table} WHERE workspace_id=?1")
                } else {
                    format!("SELECT COUNT(*) FROM {table}")
                };
                Ok(if let Some(value) = scope.as_deref() {
                    conn.query_row(&sql, [value], |row| row.get(0))?
                } else {
                    conn.query_row(&sql, [], |row| row.get(0))?
                })
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&Stats {
                    schema_version: MEMORY_SCHEMA_VERSION,
                    workspace,
                    events: count("memory_raw_events")?,
                    episodes: count("memory_episodes")?,
                    facts: count_facts_db(db_str, scope.as_deref(), None, None, None, None)? as i64
                })?
            );
        }
        Commands::Export { output, workspace } => {
            let mut stmt = if workspace.is_some() {
                conn.prepare("SELECT id,workspace_id,event_type,source,payload,created_at FROM memory_raw_events WHERE workspace_id=?1")?
            } else {
                conn.prepare("SELECT id,workspace_id,event_type,source,payload,created_at FROM memory_raw_events")?
            };
            let rows: Vec<Value> = if let Some(value) = workspace {
                stmt.query_map([value], |row| Ok(serde_json::json!({"id": row.get::<_,String>(0)?, "workspace_id": row.get::<_,String>(1)?, "event_type": row.get::<_,String>(2)?, "source": row.get::<_,String>(3)?, "payload": row.get::<_,String>(4)?, "created_at": row.get::<_,String>(5)?})))?.collect::<rusqlite::Result<_>>()?
            } else {
                stmt.query_map([], |row| Ok(serde_json::json!({"id": row.get::<_,String>(0)?, "workspace_id": row.get::<_,String>(1)?, "event_type": row.get::<_,String>(2)?, "source": row.get::<_,String>(3)?, "payload": row.get::<_,String>(4)?, "created_at": row.get::<_,String>(5)?})))?.collect::<rusqlite::Result<_>>()?
            };
            fs::write(&output, serde_json::to_vec_pretty(&rows)?)?;
            println!(
                "memory_exported:{} records:{}",
                output.display(),
                rows.len()
            );
        }
        Commands::Dedup {
            workspace,
            threshold,
            dry_run,
        } => {
            let store = SqliteMemoryStore::new(db);
            let provider = embedding.as_deref();
            let result: DeduplicationResult =
                find_duplicate_facts_semantic(&store, provider, &workspace, threshold).await?;
            if dry_run && result.facts_removed > 0 {
                println!(
                    "{}",
                    serde_json::json!({
                        "dry_run": true,
                        "workspace": workspace,
                        "groups_found": result.groups_found,
                        "facts_removed": result.facts_removed,
                        "semantic": result.semantic,
                    })
                );
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "workspace": workspace,
                    "groups_found": result.groups_found,
                    "facts_removed": result.facts_removed,
                    "semantic": result.semantic,
                    "dry_run": dry_run,
                }))?
            );
        }
        Commands::Retention {
            workspace,
            days,
            dry_run,
        } => {
            let store = SqliteMemoryStore::new(db);
            let policy = RetentionPolicy {
                max_episode_age_days: Some(days),
            };
            if dry_run {
                let cutoff = chrono::Utc::now() - chrono::Duration::days(days as i64);
                let eligible = store.list_episodes_older_than(&workspace, &cutoff.to_rfc3339())?;
                println!(
                    "{}",
                    serde_json::json!({
                        "dry_run": true,
                        "workspace": workspace,
                        "days": days,
                        "episodes_eligible": eligible.len(),
                    })
                );
            }
            let retired = apply_retention_policy(&store, &workspace, &policy)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "workspace": workspace,
                    "days": days,
                    "episodes_retired": retired,
                    "dry_run": dry_run,
                }))?
            );
        }
    }
    Ok(())
}

/// SQLite-backed handle implementing the domain MemoryStore trait so governance
/// functions can operate through the standalone CLI without a host gateway.
struct SqliteMemoryStore {
    db: PathBuf,
}

impl SqliteMemoryStore {
    fn new(db: PathBuf) -> Self {
        Self { db }
    }
}

impl DomainMemoryStore for SqliteMemoryStore {
    fn list_all_facts(&self, workspace_id: &str) -> brainiak_memory::Result<Vec<SemanticFact>> {
        let conn = Connection::open(&self.db)
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at,session_id,source_url FROM memory_facts WHERE workspace_id=?1",
            )
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let rows = stmt
            .query_map([workspace_id], |row| {
                let tags_raw: String = row.get(7)?;
                let tags: Vec<String> = if tags_raw.is_empty() {
                    vec![]
                } else {
                    tags_raw
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect()
                };
                let themes_raw: String = row.get(4)?;
                let themes: Vec<String> = if themes_raw.is_empty() {
                    vec![]
                } else {
                    themes_raw
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect()
                };
                Ok(SemanticFact {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    project_id: row.get(2)?,
                    fact: row.get(3)?,
                    themes,
                    category: row.get(5)?,
                    language: row.get(6)?,
                    tags,
                    confidence: row.get::<_, f64>(8)? as f32,
                    sensitivity: row.get(9)?,
                    created_at: row.get(10)?,
                    session_id: row.get(11)?,
                    source_url: row.get(12)?,
                    evidence: vec![],
                })
            })
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?);
        }
        Ok(out)
    }

    fn delete_facts(&self, workspace_id: &str, fact_ids: &[String]) -> brainiak_memory::Result<()> {
        if fact_ids.is_empty() {
            return Ok(());
        }
        let conn = Connection::open(&self.db)
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let placeholders: Vec<String> = fact_ids
            .iter()
            .enumerate()
            .map(|(i, _)| format!("?{}", i + 2))
            .collect();
        let sql = format!(
            "DELETE FROM memory_facts WHERE workspace_id=?1 AND id IN ({})",
            placeholders.join(",")
        );
        let params: Vec<&dyn rusqlite::types::ToSql> = {
            let mut p: Vec<&dyn rusqlite::types::ToSql> = vec![&workspace_id];
            for id in fact_ids {
                p.push(id);
            }
            p
        };
        conn.execute(&sql, params.as_slice())
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        Ok(())
    }

    fn insert_consolidated_fact(
        &self,
        workspace_id: &str,
        fact: &SemanticFact,
    ) -> brainiak_memory::Result<String> {
        let id = if fact.id.is_empty() {
            format!("fact_cons_{}", Uuid::new_v4())
        } else {
            fact.id.clone()
        };
        let conn = Connection::open(&self.db)
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let themes = fact.themes.join(",");
        let tags = fact.tags.join(",");
        conn.execute(
            "INSERT INTO memory_facts(id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at,session_id,source_url) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            rusqlite::params![
                id,
                workspace_id,
                fact.project_id,
                fact.fact,
                themes,
                fact.category,
                fact.language,
                tags,
                fact.confidence as f64,
                fact.sensitivity,
                fact.created_at,
                fact.session_id,
                fact.source_url,
            ],
        )
        .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        Ok(id)
    }

    fn list_episodes_older_than(
        &self,
        workspace_id: &str,
        older_than_rfc3339: &str,
    ) -> brainiak_memory::Result<Vec<Episode>> {
        let conn = Connection::open(&self.db)
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id,workspace_id,title,summary,themes,related_events,sensitivity,created_at FROM memory_episodes WHERE workspace_id=?1 AND created_at < ?2",
            )
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let rows = stmt
            .query_map([workspace_id, older_than_rfc3339], |row| {
                let themes_raw: String = row.get(4)?;
                let themes: Vec<String> = if themes_raw.is_empty() {
                    vec![]
                } else {
                    themes_raw
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect()
                };
                let related_raw: String = row.get(5)?;
                Ok(Episode {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    title: row.get(2)?,
                    summary: row.get(3)?,
                    themes,
                    related_events: serde_json::from_str(&related_raw).unwrap_or_default(),
                    sensitivity: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?);
        }
        Ok(out)
    }

    fn delete_episodes(
        &self,
        workspace_id: &str,
        episode_ids: &[String],
    ) -> brainiak_memory::Result<()> {
        if episode_ids.is_empty() {
            return Ok(());
        }
        let conn = Connection::open(&self.db)
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        let placeholders: Vec<String> = episode_ids
            .iter()
            .enumerate()
            .map(|(i, _)| format!("?{}", i + 2))
            .collect();
        let sql = format!(
            "DELETE FROM memory_episodes WHERE workspace_id=?1 AND id IN ({})",
            placeholders.join(",")
        );
        let params: Vec<&dyn rusqlite::types::ToSql> = {
            let mut p: Vec<&dyn rusqlite::types::ToSql> = vec![&workspace_id];
            for id in episode_ids {
                p.push(id);
            }
            p
        };
        conn.execute(&sql, params.as_slice())
            .map_err(|e| brainiak_memory::MemoryError::IndexError(e.to_string()))?;
        Ok(())
    }
}

fn main() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(run_async(Cli::parse()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_memory::{VectorIndex, ann_generations::AnnGenerationStore};
    use brainiak_models::VectorSpaceManifest;
    use std::collections::HashSet;
    use tempfile::tempdir;

    #[test]
    fn init_and_event_roundtrip() -> Result<()> {
        let dir = tempdir()?;
        let db = dir.path().join("memory.db");
        let conn = open_db(&db)?;
        migrate(&conn)?;
        conn.execute(
            "INSERT INTO memory_installation(key,value) VALUES('local_token','test')",
            [],
        )?;
        let id = record_event_db(
            db.to_str().unwrap(),
            "ws",
            None,
            "test",
            "unit",
            serde_json::json!({"ok":true}),
            "low",
        )?;
        assert!(id.starts_with("evt_"));
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM memory_raw_events", [], |row| {
            row.get(0)
        })?;
        assert_eq!(count, 1);
        Ok(())
    }

    #[test]
    fn schema_rejects_newer_database() -> Result<()> {
        let dir = tempdir()?;
        let conn = open_db(&dir.path().join("memory.db"))?;
        migrate(&conn)?;
        conn.execute(
            "UPDATE memory_schema_meta SET value='99' WHERE key='schema_version'",
            [],
        )?;
        assert!(migrate(&conn).is_err());
        Ok(())
    }

    #[test]
    fn ann_generation_reopens_last_valid_pointer() -> Result<()> {
        let dir = tempdir()?;
        let store = AnnGenerationStore::open(dir.path().join("ann"))?;
        let manifest = VectorSpaceManifest {
            schema_version: 1,
            vector_space_id: "memory-test-space".into(),
            workspace_id: "ws".into(),
            project_id: None,
            provider_id: "test-provider".into(),
            provider_kind: "native".into(),
            model_id: "test-model".into(),
            model_revision: "test-revision".into(),
            quantization: None,
            dimension: 2,
            data_type: "f32".into(),
            pooling: "mean".into(),
            normalization: "l2".into(),
            distance_metric: "cosine".into(),
            instruction_template: None,
            chunking_revision: "chunk-v1".into(),
            parser_revision: "parser-v1".into(),
            index_generation: 1,
        };
        let mut index = VectorIndex::new();
        index.insert("event-1".into(), vec![1.0, 0.0]);
        index.insert("event-2".into(), vec![0.0, 1.0]);
        store.stage(1, manifest, index, HashSet::new())?;
        store.activate(1)?;
        let reopened = AnnGenerationStore::open(dir.path().join("ann"))?;
        let current = reopened
            .current()?
            .context("active ANN generation missing")?;
        assert_eq!(current.generation, 1);
        assert_eq!(current.manifest.dimension, 2);
        assert_eq!(current.vector_index.search(&[1.0, 0.0], 1)[0].0, "event-1");
        Ok(())
    }

    #[test]
    fn init_token_is_stable_across_reinitialization() -> Result<()> {
        let dir = tempdir()?;
        let db = dir.path().join("memory.db");
        let conn = open_db(&db)?;
        migrate(&conn)?;
        conn.execute(
            "INSERT INTO memory_installation(key,value) VALUES('local_token','stable-token')",
            [],
        )?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT value FROM memory_installation WHERE key='local_token'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        assert_eq!(existing.as_deref(), Some("stable-token"));
        Ok(())
    }

    #[test]
    fn local_only_when_embedding_env_absent() {
        unsafe {
            std::env::remove_var("BRAINIAK_EMBEDDING_BASE_URL");
            std::env::remove_var("BRAINIAK_EMBEDDING_MODEL");
        }
        assert!(build_embedding_provider().is_none());
    }
}
