//! brainiak-sync — multi-device sync via user-owned cloud databases.
//!
//! Users bring their own database credentials.  Brainiak never hosts or has
//! access to the actual data.  Each provider maps memory episodes/facts/events
//! to tables/documents in the user's DB using that provider's HTTP API.
//!
//! # Supported providers
//! | Key            | Technology       | Auth            |
//! |----------------|------------------|-----------------|
//! | `supabase`     | PostgreSQL REST  | anon/service key|
//! | `turso`        | libsql (SQLite)  | auth token      |
//! | `neon`         | PostgreSQL HTTP  | connection str  |
//! | `planetscale`  | MySQL HTTP       | service token   |
//! | `mongo_atlas`  | MongoDB Data API | API key         |
//!
//! # Quick start
//! ```no_run
//! use brainiak_sync::{SyncConfig, create_sync_provider};
//!
//! let cfg = SyncConfig {
//!     provider: "supabase".to_string(),
//!     url: "https://abc.supabase.co".to_string(),
//!     api_key_ref: "env:SUPABASE_SERVICE_ROLE_KEY".to_string(),
//!     database_name: "postgres".to_string(),
//!     conflict_strategy: "last_write_wins".to_string(),
//! };
//! ```

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use base64::Engine as _;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Core data structures
// ---------------------------------------------------------------------------

/// Serialised snapshot of a workspace's memory, used in both push and pull.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncPayload {
    pub episodes: Vec<serde_json::Value>,
    pub facts: Vec<serde_json::Value>,
    pub events: Vec<serde_json::Value>,
    /// RFC3339 timestamp of when this payload was generated.
    pub synced_at: String,
    /// Schema version — increment when columns/fields change.
    pub schema_version: u32,
}

/// Statistics returned by a push/pull operation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncStats {
    pub pushed_episodes: usize,
    pub pushed_facts: usize,
    pub pushed_events: usize,
    pub pulled_episodes: usize,
    pub pulled_facts: usize,
    pub pulled_events: usize,
    pub conflicts_skipped: usize,
    pub error: Option<String>,
}

/// Status for a workspace's sync state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncStatus {
    pub provider: String,
    pub workspace_id: String,
    pub last_push_at: Option<String>,
    pub last_pull_at: Option<String>,
    pub remote_reachable: bool,
    pub error: Option<String>,
}

/// Configuration for a sync provider — stored in `app_config` table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    /// Provider key: "supabase" | "turso" | "neon" | "planetscale" | "mongo_atlas"
    pub provider: String,
    /// Base URL for the provider API.
    pub url: String,
    /// API key / token. Use `env:VAR_NAME` or `keychain:NAME` schemes.
    pub api_key_ref: String,
    /// Database name (Supabase: "postgres"; Turso: DB name; Neon: project name).
    pub database_name: String,
    /// Conflict strategy: "last_write_wins" (default) | "local_wins" | "remote_wins"
    pub conflict_strategy: String,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            provider: "supabase".to_string(),
            url: String::new(),
            api_key_ref: String::new(),
            database_name: "postgres".to_string(),
            conflict_strategy: "last_write_wins".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// SyncProvider trait
// ---------------------------------------------------------------------------

#[async_trait]
pub trait SyncProvider: Send + Sync {
    fn name(&self) -> &str;

    /// Push local data to the remote database.
    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats>;

    /// Pull remote data updated since `since` (RFC3339).  Pass `None` for full pull.
    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload>;

    /// Check remote reachability.
    async fn status(&self, workspace_id: &str) -> Result<SyncStatus>;
}

// ---------------------------------------------------------------------------
// Secret ref resolver
// ---------------------------------------------------------------------------

fn resolve_secret(ref_str: &str) -> Result<String> {
    if let Some(var) = ref_str.strip_prefix("env:") {
        std::env::var(var).map_err(|_| anyhow!("env var '{}' not set", var))
    } else if ref_str.starts_with("keychain:") {
        Err(anyhow!(
            "keychain: secret refs require the brainiak-auth crate"
        ))
    } else {
        Ok(ref_str.to_string())
    }
}

// ---------------------------------------------------------------------------
// SupabaseSync — PostgREST REST API
// ---------------------------------------------------------------------------

/// Syncs to a Supabase project using the PostgREST REST API.
///
/// Schema setup (run once in Supabase SQL editor):
/// ```sql
/// -- see SUPABASE_SCHEMA_SQL constant for the full SQL
/// ```
pub struct SupabaseSync {
    pub url: String,
    pub api_key: String,
    pub conflict_strategy: String,
    client: reqwest::Client,
}

impl SupabaseSync {
    pub fn from_config(cfg: &SyncConfig) -> Result<Self> {
        let api_key = resolve_secret(&cfg.api_key_ref)?;
        Ok(Self {
            url: cfg.url.trim_end_matches('/').to_string(),
            api_key,
            conflict_strategy: cfg.conflict_strategy.clone(),
            client: reqwest::Client::new(),
        })
    }

    fn rest_url(&self, table: &str) -> String {
        format!("{}/rest/v1/{}", self.url, table)
    }

    fn auth_headers(&self) -> [(&'static str, String); 2] {
        [
            ("apikey", self.api_key.clone()),
            ("Authorization", format!("Bearer {}", self.api_key)),
        ]
    }
}

#[async_trait]
impl SyncProvider for SupabaseSync {
    fn name(&self) -> &str {
        "supabase"
    }

    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats> {
        let mut stats = SyncStats::default();
        let [ak, auth] = self.auth_headers();

        for (table, items, pushed) in [
            (
                "brainiak_episodes",
                &data.episodes,
                &mut stats.pushed_episodes,
            ),
            ("brainiak_facts", &data.facts, &mut stats.pushed_facts),
            ("brainiak_events", &data.events, &mut stats.pushed_events),
        ] {
            if items.is_empty() {
                continue;
            }
            // Inject workspace_id and filter by it
            let with_ws: Vec<serde_json::Value> = items
                .iter()
                .cloned()
                .map(|mut v| {
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert(
                            "workspace_id".to_string(),
                            serde_json::Value::String(workspace_id.to_string()),
                        );
                    }
                    v
                })
                .collect();

            let resp = self
                .client
                .post(self.rest_url(table))
                .header(ak.0, &ak.1)
                .header(auth.0, &auth.1)
                .header("Content-Type", "application/json")
                .header("Prefer", "resolution=merge-duplicates,return=minimal")
                .json(&with_ws)
                .send()
                .await?;

            if resp.status().is_success() {
                *pushed = with_ws.len();
            } else {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                stats.error = Some(format!("{table} push failed ({st}): {body}"));
                break;
            }
        }
        Ok(stats)
    }

    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload> {
        let [ak, auth] = self.auth_headers();
        let mut payload = SyncPayload {
            synced_at: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
            ..Default::default()
        };

        for (table, dest) in [
            ("brainiak_episodes", &mut payload.episodes),
            ("brainiak_facts", &mut payload.facts),
            ("brainiak_events", &mut payload.events),
        ] {
            let mut url = format!(
                "{}?workspace_id=eq.{}&order=created_at.asc",
                self.rest_url(table),
                workspace_id
            );
            if let Some(ts) = since {
                url.push_str(&format!("&created_at=gt.{}", ts));
            }
            let resp = self
                .client
                .get(&url)
                .header(ak.0, &ak.1)
                .header(auth.0, &auth.1)
                .header("Accept", "application/json")
                .send()
                .await?;
            if resp.status().is_success() {
                let rows: Vec<serde_json::Value> = resp.json().await.unwrap_or_default();
                *dest = rows;
            }
        }
        Ok(payload)
    }

    async fn status(&self, workspace_id: &str) -> Result<SyncStatus> {
        let [ak, auth] = self.auth_headers();
        let url = format!(
            "{}?workspace_id=eq.{}&limit=1",
            self.rest_url("brainiak_episodes"),
            workspace_id
        );
        let reachable = self
            .client
            .get(&url)
            .header(ak.0, &ak.1)
            .header(auth.0, &auth.1)
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false);
        Ok(SyncStatus {
            provider: "supabase".to_string(),
            workspace_id: workspace_id.to_string(),
            remote_reachable: reachable,
            ..Default::default()
        })
    }
}

// ---------------------------------------------------------------------------
// TursoSync — libsql HTTP pipeline API
// ---------------------------------------------------------------------------

/// Syncs to a Turso / libsql database using the HTTP pipeline API.
///
/// Schema setup (run once):
/// ```sql
/// -- see TURSO_SCHEMA_SQL constant
/// ```
pub struct TursoSync {
    pub url: String,
    pub auth_token: String,
    pub conflict_strategy: String,
    client: reqwest::Client,
}

impl TursoSync {
    pub fn from_config(cfg: &SyncConfig) -> Result<Self> {
        let auth_token = resolve_secret(&cfg.api_key_ref)?;
        Ok(Self {
            url: cfg.url.trim_end_matches('/').to_string(),
            auth_token,
            conflict_strategy: cfg.conflict_strategy.clone(),
            client: reqwest::Client::new(),
        })
    }

    fn pipeline_url(&self) -> String {
        format!("{}/v2/pipeline", self.url)
    }

    async fn execute_sql(&self, stmts: Vec<serde_json::Value>) -> Result<serde_json::Value> {
        let body = serde_json::json!({ "requests": stmts });
        let resp = self
            .client
            .post(self.pipeline_url())
            .header("Authorization", format!("Bearer {}", self.auth_token))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Turso pipeline failed ({st}): {body}"));
        }
        Ok(resp.json().await?)
    }
}

#[async_trait]
impl SyncProvider for TursoSync {
    fn name(&self) -> &str {
        "turso"
    }

    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats> {
        let mut stats = SyncStats::default();
        let mut stmts: Vec<serde_json::Value> = Vec::new();

        for ep in &data.episodes {
            let id = ep.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let title = ep.get("title").and_then(|v| v.as_str()).unwrap_or_default();
            let summary = ep
                .get("summary")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let themes = ep.get("themes").map(|v| v.to_string()).unwrap_or_default();
            let sensitivity = ep
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            stmts.push(serde_json::json!({
                "type": "execute",
                "stmt": {
                    "sql": "INSERT OR REPLACE INTO brainiak_episodes(id,workspace_id,title,summary,themes,sensitivity) VALUES (?,?,?,?,?,?)",
                    "args": [{"type":"text","value":id},{"type":"text","value":workspace_id},{"type":"text","value":title},{"type":"text","value":summary},{"type":"text","value":themes},{"type":"text","value":sensitivity}]
                }
            }));
            stats.pushed_episodes += 1;
        }

        for fact in &data.facts {
            let id = fact.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let f = fact
                .get("fact")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let themes = fact
                .get("themes")
                .map(|v| v.to_string())
                .unwrap_or_default();
            let confidence = fact
                .get("confidence")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5);
            let sensitivity = fact
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            stmts.push(serde_json::json!({
                "type": "execute",
                "stmt": {
                    "sql": "INSERT OR REPLACE INTO brainiak_facts(id,workspace_id,fact,themes,confidence,sensitivity) VALUES (?,?,?,?,?,?)",
                    "args": [{"type":"text","value":id},{"type":"text","value":workspace_id},{"type":"text","value":f},{"type":"text","value":themes},{"type":"float","value":confidence},{"type":"text","value":sensitivity}]
                }
            }));
            stats.pushed_facts += 1;
        }

        for ev in &data.events {
            let id = ev.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let et = ev
                .get("event_type")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let source = ev
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("brainiak");
            let payload = ev.get("payload").map(|v| v.to_string()).unwrap_or_default();
            let sensitivity = ev
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            stmts.push(serde_json::json!({
                "type": "execute",
                "stmt": {
                    "sql": "INSERT OR IGNORE INTO brainiak_events(id,workspace_id,event_type,source,payload,sensitivity) VALUES (?,?,?,?,?,?)",
                    "args": [{"type":"text","value":id},{"type":"text","value":workspace_id},{"type":"text","value":et},{"type":"text","value":source},{"type":"text","value":payload},{"type":"text","value":sensitivity}]
                }
            }));
            stats.pushed_events += 1;
        }

        if !stmts.is_empty() {
            stmts.push(serde_json::json!({"type": "close"}));
            if let Err(e) = self.execute_sql(stmts).await {
                stats.error = Some(e.to_string());
            }
        }
        Ok(stats)
    }

    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload> {
        let mut payload = SyncPayload {
            synced_at: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
            ..Default::default()
        };

        let since_clause = since
            .map(|s| format!(" AND created_at > '{s}'"))
            .unwrap_or_default();

        let stmts = vec![
            serde_json::json!({"type":"execute","stmt":{"sql":format!("SELECT id,workspace_id,title,summary,themes,sensitivity,created_at FROM brainiak_episodes WHERE workspace_id=?{since_clause}"), "args":[{"type":"text","value":workspace_id}]}}),
            serde_json::json!({"type":"execute","stmt":{"sql":format!("SELECT id,workspace_id,fact,themes,confidence,sensitivity,created_at FROM brainiak_facts WHERE workspace_id=?{since_clause}"), "args":[{"type":"text","value":workspace_id}]}}),
            serde_json::json!({"type":"execute","stmt":{"sql":format!("SELECT id,workspace_id,event_type,source,payload,sensitivity,created_at FROM brainiak_events WHERE workspace_id=?{since_clause}"), "args":[{"type":"text","value":workspace_id}]}}),
            serde_json::json!({"type":"close"}),
        ];

        let result = self.execute_sql(stmts).await?;
        if let Some(results) = result.get("results").and_then(|v| v.as_array()) {
            // Parse each result set into episodes/facts/events
            let tables = [
                &mut payload.episodes,
                &mut payload.facts,
                &mut payload.events,
            ];
            for (i, dest) in tables.into_iter().enumerate() {
                if let Some(set) = results.get(i)
                    && let Some(rows) = set
                        .get("response")
                        .and_then(|r| r.get("result"))
                        .and_then(|r| r.get("rows"))
                        .and_then(|v| v.as_array())
                {
                    *dest = rows.to_vec();
                }
            }
        }
        Ok(payload)
    }

    async fn status(&self, workspace_id: &str) -> Result<SyncStatus> {
        let stmts = vec![
            serde_json::json!({"type":"execute","stmt":{"sql":"SELECT 1","args":[]}}),
            serde_json::json!({"type":"close"}),
        ];
        let reachable = self.execute_sql(stmts).await.is_ok();
        Ok(SyncStatus {
            provider: "turso".to_string(),
            workspace_id: workspace_id.to_string(),
            remote_reachable: reachable,
            ..Default::default()
        })
    }
}

// ---------------------------------------------------------------------------
// NeonSync — Neon serverless PostgreSQL HTTP API
// ---------------------------------------------------------------------------

/// Syncs to a Neon project using the serverless HTTP driver.
///
/// `url` should be the Neon HTTP endpoint:
/// `https://{project-id}.{region}.aws.neon.tech`
/// `api_key_ref` is the connection string or password: `env:DATABASE_URL`
pub struct NeonSync {
    pub http_url: String,
    pub auth_header: String,
    pub conflict_strategy: String,
    client: reqwest::Client,
}

impl NeonSync {
    pub fn from_config(cfg: &SyncConfig) -> Result<Self> {
        let api_key = resolve_secret(&cfg.api_key_ref)?;
        // Accept either a raw token or a Neon connection string.
        // If it looks like a connection URL, extract the password portion.
        let auth_header = if let Some(rest) = api_key.strip_prefix("postgres://") {
            // format: user:password@host/db — grab token between ':' and '@'
            let token = rest
                .split_once(':')
                .and_then(|(_, after_colon)| after_colon.split('@').next())
                .unwrap_or(&api_key);
            format!("Bearer {token}")
        } else {
            format!("Bearer {api_key}")
        };
        Ok(Self {
            http_url: cfg.url.trim_end_matches('/').to_string(),
            auth_header,
            conflict_strategy: cfg.conflict_strategy.clone(),
            client: reqwest::Client::new(),
        })
    }

    async fn sql(&self, query: &str, params: Vec<serde_json::Value>) -> Result<serde_json::Value> {
        let body = serde_json::json!({"query": query, "params": params});
        let resp = self
            .client
            .post(format!("{}/sql", self.http_url))
            .header("Authorization", &self.auth_header)
            .header("Content-Type", "application/json")
            .header("Neon-Connection-String", "")
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Neon HTTP failed ({st}): {body}"));
        }
        Ok(resp.json().await?)
    }
}

#[async_trait]
impl SyncProvider for NeonSync {
    fn name(&self) -> &str {
        "neon"
    }

    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats> {
        let mut stats = SyncStats::default();
        for ep in &data.episodes {
            let id = ep.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let title = ep.get("title").and_then(|v| v.as_str()).unwrap_or_default();
            let summary = ep
                .get("summary")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let themes = ep
                .get("themes")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "[]".to_string());
            let sensitivity = ep
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let res = self.sql(
                "INSERT INTO brainiak_episodes(id,workspace_id,title,summary,themes,sensitivity) \
                 VALUES($1,$2,$3,$4,$5::jsonb,$6) ON CONFLICT(id) DO UPDATE SET \
                 title=EXCLUDED.title, summary=EXCLUDED.summary",
                vec![
                    serde_json::json!(id), serde_json::json!(workspace_id),
                    serde_json::json!(title), serde_json::json!(summary),
                    serde_json::json!(themes), serde_json::json!(sensitivity),
                ],
            ).await;
            if res.is_ok() {
                stats.pushed_episodes += 1;
            }
        }
        for fact in &data.facts {
            let id = fact.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let f = fact
                .get("fact")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let themes = fact
                .get("themes")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "[]".to_string());
            let confidence = fact
                .get("confidence")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5);
            let sensitivity = fact
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let res = self.sql(
                "INSERT INTO brainiak_facts(id,workspace_id,fact,themes,confidence,sensitivity) \
                 VALUES($1,$2,$3,$4::jsonb,$5,$6) ON CONFLICT(id) DO UPDATE SET fact=EXCLUDED.fact",
                vec![
                    serde_json::json!(id), serde_json::json!(workspace_id),
                    serde_json::json!(f), serde_json::json!(themes),
                    serde_json::json!(confidence), serde_json::json!(sensitivity),
                ],
            ).await;
            if res.is_ok() {
                stats.pushed_facts += 1;
            }
        }
        for ev in &data.events {
            let id = ev.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let et = ev
                .get("event_type")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let source = ev
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("brainiak");
            let payload_s = ev.get("payload").map(|v| v.to_string()).unwrap_or_default();
            let sensitivity = ev
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let res = self.sql(
                "INSERT INTO brainiak_events(id,workspace_id,event_type,source,payload,sensitivity) \
                 VALUES($1,$2,$3,$4,$5::jsonb,$6) ON CONFLICT(id) DO NOTHING",
                vec![
                    serde_json::json!(id), serde_json::json!(workspace_id),
                    serde_json::json!(et), serde_json::json!(source),
                    serde_json::json!(payload_s), serde_json::json!(sensitivity),
                ],
            ).await;
            if res.is_ok() {
                stats.pushed_events += 1;
            }
        }
        Ok(stats)
    }

    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload> {
        let mut payload = SyncPayload {
            synced_at: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
            ..Default::default()
        };
        let since_clause = since
            .map(|s| format!(" AND created_at > '{s}'"))
            .unwrap_or_default();

        for (sql, dest) in [
            (
                format!(
                    "SELECT row_to_json(t) FROM brainiak_episodes t WHERE workspace_id=$1{since_clause}"
                ),
                &mut payload.episodes,
            ),
            (
                format!(
                    "SELECT row_to_json(t) FROM brainiak_facts t WHERE workspace_id=$1{since_clause}"
                ),
                &mut payload.facts,
            ),
            (
                format!(
                    "SELECT row_to_json(t) FROM brainiak_events t WHERE workspace_id=$1{since_clause}"
                ),
                &mut payload.events,
            ),
        ] {
            if let Ok(result) = self.sql(&sql, vec![serde_json::json!(workspace_id)]).await
                && let Some(rows) = result.get("rows").and_then(|v| v.as_array())
            {
                *dest = rows.iter().filter_map(|r| r.get(0).cloned()).collect();
            }
        }
        Ok(payload)
    }

    async fn status(&self, workspace_id: &str) -> Result<SyncStatus> {
        let reachable = self.sql("SELECT 1", vec![]).await.is_ok();
        Ok(SyncStatus {
            provider: "neon".to_string(),
            workspace_id: workspace_id.to_string(),
            remote_reachable: reachable,
            ..Default::default()
        })
    }
}

// ---------------------------------------------------------------------------
// PlanetScaleSync — PlanetScale MySQL HTTP API (gRPC-web)
// ---------------------------------------------------------------------------

/// Syncs to a PlanetScale database using the Vitess/PlanetScale gRPC-web HTTP endpoint.
///
/// Create a service token in the PlanetScale UI (Settings → Service tokens) and pass
/// it as `api_key_ref`.  The token format is `org_name:token_value`.
///
/// `url` should be the PlanetScale Database HTTP endpoint:
/// `https://main-{db_name}-{org}.connect.psdb.cloud`
///
/// PlanetScale uses MySQL 8.0 syntax (JSON functions, upserts via `INSERT ... ON DUPLICATE KEY UPDATE`).
pub struct PlanetScaleSync {
    pub http_url: String,
    pub auth_header: String,
    pub conflict_strategy: String,
    pub database_name: String,
    client: reqwest::Client,
}

impl PlanetScaleSync {
    pub fn from_config(cfg: &SyncConfig) -> Result<Self> {
        let api_key = resolve_secret(&cfg.api_key_ref)?;
        // PlanetScale service tokens are "org:token" — split and use Basic auth.
        let auth_header = if let Some((user, pass)) = api_key.split_once(':') {
            let creds = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
            format!("Basic {creds}")
        } else {
            format!("Bearer {api_key}")
        };
        Ok(Self {
            http_url: cfg.url.trim_end_matches('/').to_string(),
            auth_header,
            conflict_strategy: cfg.conflict_strategy.clone(),
            database_name: cfg.database_name.clone(),
            client: reqwest::Client::new(),
        })
    }

    /// Execute a single SQL statement via PlanetScale's gRPC-web HTTP endpoint.
    async fn execute(
        &self,
        query: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        let body = serde_json::json!({
            "query": query,
            "session": null,
            "args": args,
        });
        let resp = self
            .client
            .post(format!("{}/psdb.v1.Database/Execute", self.http_url))
            .header("Authorization", &self.auth_header)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("PlanetScale query failed ({st}): {body}"));
        }
        Ok(resp.json().await?)
    }
}

#[async_trait]
impl SyncProvider for PlanetScaleSync {
    fn name(&self) -> &str {
        "planetscale"
    }

    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats> {
        let mut stats = SyncStats::default();

        // Episodes — use INSERT ... ON DUPLICATE KEY UPDATE (MySQL upsert)
        for ep in &data.episodes {
            let id = ep.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let title = ep.get("title").and_then(|v| v.as_str()).unwrap_or_default();
            let summary = ep
                .get("summary")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let themes = ep
                .get("themes")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "[]".to_string());
            let sensitivity = ep
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let res = self.execute(
                "INSERT INTO brainiak_episodes(id,workspace_id,title,summary,themes,sensitivity) \
                 VALUES(?,?,?,?,?,?) AS new \
                 ON DUPLICATE KEY UPDATE \
                 title=new.title, summary=new.summary, themes=new.themes",
                vec![
                    serde_json::json!(id), serde_json::json!(workspace_id),
                    serde_json::json!(title), serde_json::json!(summary),
                    serde_json::json!(themes), serde_json::json!(sensitivity),
                ],
            ).await;
            if res.is_ok() {
                stats.pushed_episodes += 1;
            }
        }

        // Facts
        for fact in &data.facts {
            let id = fact.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let f = fact
                .get("fact")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let themes = fact
                .get("themes")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "[]".to_string());
            let confidence = fact
                .get("confidence")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5);
            let sensitivity = fact
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let res = self.execute(
                "INSERT INTO brainiak_facts(id,workspace_id,fact,themes,confidence,sensitivity) \
                 VALUES(?,?,?,?,?,?) AS new \
                 ON DUPLICATE KEY UPDATE fact=new.fact",
                vec![
                    serde_json::json!(id), serde_json::json!(workspace_id),
                    serde_json::json!(f), serde_json::json!(themes),
                    serde_json::json!(confidence), serde_json::json!(sensitivity),
                ],
            ).await;
            if res.is_ok() {
                stats.pushed_facts += 1;
            }
        }

        // Events — idempotent via ON DUPLICATE KEY UPDATE
        for ev in &data.events {
            let id = ev.get("id").and_then(|v| v.as_str()).unwrap_or_default();
            let et = ev
                .get("event_type")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let source = ev
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("brainiak");
            let payload_s = ev.get("payload").map(|v| v.to_string()).unwrap_or_default();
            let sensitivity = ev
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let res = self.execute(
                "INSERT INTO brainiak_events(id,workspace_id,event_type,source,payload,sensitivity) \
                 VALUES(?,?,?,?,?,?) AS new \
                 ON DUPLICATE KEY UPDATE source=new.source, payload=new.payload",
                vec![
                    serde_json::json!(id), serde_json::json!(workspace_id),
                    serde_json::json!(et), serde_json::json!(source),
                    serde_json::json!(payload_s), serde_json::json!(sensitivity),
                ],
            ).await;
            if res.is_ok() {
                stats.pushed_events += 1;
            }
        }

        Ok(stats)
    }

    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload> {
        let mut payload = SyncPayload {
            synced_at: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
            ..Default::default()
        };
        let since_clause = since
            .map(|s| format!(" AND created_at > '{s}'"))
            .unwrap_or_default();

        for (query, dest) in [
            (
                format!(
                    "SELECT id, workspace_id, title, summary, themes, sensitivity, created_at \
                 FROM brainiak_episodes WHERE workspace_id=?{since_clause} LIMIT 1000"
                ),
                &mut payload.episodes,
            ),
            (
                format!(
                    "SELECT id, workspace_id, fact, themes, confidence, sensitivity, created_at \
                 FROM brainiak_facts WHERE workspace_id=?{since_clause} LIMIT 1000"
                ),
                &mut payload.facts,
            ),
            (
                format!(
                    "SELECT id, workspace_id, event_type, source, payload, sensitivity, created_at \
                 FROM brainiak_events WHERE workspace_id=?{since_clause} LIMIT 1000"
                ),
                &mut payload.events,
            ),
        ] {
            if let Ok(result) = self
                .execute(&query, vec![serde_json::json!(workspace_id)])
                .await
                && let Some(rows) = result
                    .get("result")
                    .and_then(|v| v.get("rows"))
                    .and_then(|v| v.as_array())
            {
                // PlanetScale gRPC-web rows come as array of arrays; map them back to JSON objects
                let fields: Vec<String> = result
                    .get("result")
                    .and_then(|v| v.get("fields"))
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|f| {
                                f.get("name").and_then(|v| v.as_str()).map(String::from)
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                let mapped: Vec<serde_json::Value> = rows
                    .iter()
                    .filter_map(|row| {
                        let arr = row.as_array()?;
                        let mut obj = serde_json::Map::new();
                        for (i, field) in fields.iter().enumerate() {
                            obj.insert(
                                field.clone(),
                                arr.get(i).cloned().unwrap_or(serde_json::Value::Null),
                            );
                        }
                        Some(serde_json::Value::Object(obj))
                    })
                    .collect();
                *dest = mapped;
            }
        }

        Ok(payload)
    }

    async fn status(&self, workspace_id: &str) -> Result<SyncStatus> {
        let reachable = self.execute("SELECT 1", vec![]).await.is_ok();
        Ok(SyncStatus {
            provider: "planetscale".to_string(),
            workspace_id: workspace_id.to_string(),
            remote_reachable: reachable,
            ..Default::default()
        })
    }
}

// ---------------------------------------------------------------------------
// MongoAtlasSync — MongoDB Atlas Data API
// ---------------------------------------------------------------------------

/// Syncs to a MongoDB Atlas cluster using the Atlas Data API.
///
/// Create a Data API key in the Atlas UI and pass it as `api_key_ref`.
/// `url` should be the Data API endpoint:
/// `https://data.mongodb-api.com/app/{app-id}/endpoint/data/v1`
pub struct MongoAtlasSync {
    pub url: String,
    pub api_key: String,
    pub database: String,
    pub conflict_strategy: String,
    client: reqwest::Client,
}

impl MongoAtlasSync {
    pub fn from_config(cfg: &SyncConfig) -> Result<Self> {
        let api_key = resolve_secret(&cfg.api_key_ref)?;
        Ok(Self {
            url: cfg.url.trim_end_matches('/').to_string(),
            api_key,
            database: cfg.database_name.clone(),
            conflict_strategy: cfg.conflict_strategy.clone(),
            client: reqwest::Client::new(),
        })
    }

    async fn action(
        &self,
        action: &str,
        collection: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value> {
        // Build the envelope and merge caller-supplied fields into it.
        let mut envelope = serde_json::json!({
            "dataSource": "Cluster0",
            "database": self.database,
            "collection": collection,
        });
        if let (Some(env_obj), Some(body_obj)) = (envelope.as_object_mut(), body.as_object()) {
            for (k, v) in body_obj {
                env_obj.insert(k.clone(), v.clone());
            }
        }
        let resp = self
            .client
            .post(format!("{}/action/{action}", self.url))
            .header("api-key", &self.api_key)
            .header("Content-Type", "application/json")
            .json(&envelope)
            .send()
            .await?;
        if !resp.status().is_success() {
            let st = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("MongoDB Atlas {action} failed ({st}): {body}"));
        }
        Ok(resp.json().await?)
    }
}

#[async_trait]
impl SyncProvider for MongoAtlasSync {
    fn name(&self) -> &str {
        "mongo_atlas"
    }

    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats> {
        let mut stats = SyncStats::default();
        for (collection, items, pushed) in [
            (
                "brainiak_episodes",
                &data.episodes,
                &mut stats.pushed_episodes,
            ),
            ("brainiak_facts", &data.facts, &mut stats.pushed_facts),
            ("brainiak_events", &data.events, &mut stats.pushed_events),
        ] {
            if items.is_empty() {
                continue;
            }
            let docs: Vec<serde_json::Value> = items
                .iter()
                .map(|v| {
                    let mut d = v.clone();
                    if let Some(obj) = d.as_object_mut() {
                        obj.insert("workspace_id".to_string(), serde_json::json!(workspace_id));
                    }
                    d
                })
                .collect();
            // Use updateMany with upsert for idempotency
            for doc in &docs {
                let id = doc.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                let _ = self
                    .action(
                        "updateOne",
                        collection,
                        serde_json::json!({
                            "filter": {"id": id, "workspace_id": workspace_id},
                            "update": {"$set": doc},
                            "upsert": true
                        }),
                    )
                    .await;
                *pushed += 1;
            }
        }
        Ok(stats)
    }

    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload> {
        let mut payload = SyncPayload {
            synced_at: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
            ..Default::default()
        };
        let mut filter = serde_json::json!({"workspace_id": workspace_id});
        if let Some(ts) = since
            && let Some(obj) = filter.as_object_mut()
        {
            obj.insert("created_at".to_string(), serde_json::json!({"$gt": ts}));
        }
        for (collection, dest) in [
            ("brainiak_episodes", &mut payload.episodes),
            ("brainiak_facts", &mut payload.facts),
            ("brainiak_events", &mut payload.events),
        ] {
            if let Ok(result) = self
                .action(
                    "find",
                    collection,
                    serde_json::json!({"filter": filter, "limit": 1000}),
                )
                .await
                && let Some(docs) = result.get("documents").and_then(|v| v.as_array())
            {
                *dest = docs.clone();
            }
        }
        Ok(payload)
    }

    async fn status(&self, workspace_id: &str) -> Result<SyncStatus> {
        let reachable = self
            .action(
                "find",
                "brainiak_episodes",
                serde_json::json!({
                    "filter": {"workspace_id": workspace_id},
                    "limit": 1
                }),
            )
            .await
            .is_ok();
        Ok(SyncStatus {
            provider: "mongo_atlas".to_string(),
            workspace_id: workspace_id.to_string(),
            remote_reachable: reachable,
            ..Default::default()
        })
    }
}

// ---------------------------------------------------------------------------
// Schema templates — copy-paste SQL/JSON for initial DB setup
// ---------------------------------------------------------------------------

/// PostgreSQL schema for Supabase and Neon.
pub const POSTGRES_SCHEMA_SQL: &str = r#"
-- Run this in your Supabase/Neon SQL editor once to set up brainiak sync tables.
-- Row-Level Security (RLS) is optional but recommended for Supabase.

CREATE TABLE IF NOT EXISTS brainiak_episodes (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL,
  title         TEXT NOT NULL,
  summary       TEXT NOT NULL,
  themes        JSONB    DEFAULT '[]',
  sensitivity   TEXT     DEFAULT 'normal',
  embedding     FLOAT[]  DEFAULT NULL,
  created_at    TIMESTAMPTZ DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS brainiak_facts (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL,
  fact          TEXT NOT NULL,
  themes        JSONB   DEFAULT '[]',
  confidence    REAL    DEFAULT 0.5,
  sensitivity   TEXT    DEFAULT 'normal',
  created_at    TIMESTAMPTZ DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS brainiak_events (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL,
  event_type    TEXT NOT NULL,
  source        TEXT DEFAULT 'brainiak',
  payload       JSONB DEFAULT '{}',
  sensitivity   TEXT DEFAULT 'normal',
  created_at    TIMESTAMPTZ DEFAULT NOW()
);

-- Optional: enable Row Level Security
-- ALTER TABLE brainiak_episodes ENABLE ROW LEVEL SECURITY;
-- CREATE POLICY "workspace_isolation" ON brainiak_episodes
--   USING (workspace_id = current_setting('app.workspace_id'));
"#;

/// SQLite-compatible schema for Turso / libsql.
pub const TURSO_SCHEMA_SQL: &str = r#"
-- Run via the Turso CLI or HTTP API before first sync:
-- turso db shell <db-name> < this_file.sql

CREATE TABLE IF NOT EXISTS brainiak_episodes (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL,
  title         TEXT NOT NULL,
  summary       TEXT NOT NULL,
  themes        TEXT DEFAULT '[]',
  sensitivity   TEXT DEFAULT 'normal',
  created_at    TEXT DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS brainiak_facts (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL,
  fact          TEXT NOT NULL,
  themes        TEXT DEFAULT '[]',
  confidence    REAL DEFAULT 0.5,
  sensitivity   TEXT DEFAULT 'normal',
  created_at    TEXT DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS brainiak_events (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL,
  event_type    TEXT NOT NULL,
  source        TEXT DEFAULT 'brainiak',
  payload       TEXT DEFAULT '{}',
  sensitivity   TEXT DEFAULT 'normal',
  created_at    TEXT DEFAULT (datetime('now'))
);
"#;

/// PlanetScale / MySQL — table schema.
pub const PLANETSCALE_SCHEMA_SQL: &str = r#"
-- Run via the PlanetScale deploy request flow or pscale CLI:
-- pscale shell <db-name> <branch>
-- \. this_file.sql

CREATE TABLE IF NOT EXISTS brainiak_episodes (
  id            VARCHAR(64) PRIMARY KEY,
  workspace_id  VARCHAR(64) NOT NULL,
  title         TEXT NOT NULL,
  summary       TEXT NOT NULL,
  themes        JSON DEFAULT ('[]'),
  sensitivity   VARCHAR(16) DEFAULT 'normal',
  created_at    DATETIME DEFAULT CURRENT_TIMESTAMP,
  INDEX idx_workspace_created (workspace_id, created_at)
);

CREATE TABLE IF NOT EXISTS brainiak_facts (
  id            VARCHAR(64) PRIMARY KEY,
  workspace_id  VARCHAR(64) NOT NULL,
  fact          TEXT NOT NULL,
  themes        JSON DEFAULT ('[]'),
  confidence    FLOAT DEFAULT 0.5,
  sensitivity   VARCHAR(16) DEFAULT 'normal',
  created_at    DATETIME DEFAULT CURRENT_TIMESTAMP,
  INDEX idx_workspace (workspace_id)
);

CREATE TABLE IF NOT EXISTS brainiak_events (
  id            VARCHAR(64) PRIMARY KEY,
  workspace_id  VARCHAR(64) NOT NULL,
  event_type    VARCHAR(128) NOT NULL,
  source        VARCHAR(64) DEFAULT 'brainiak',
  payload       JSON DEFAULT ('{}'),
  sensitivity   VARCHAR(16) DEFAULT 'normal',
  created_at    DATETIME DEFAULT CURRENT_TIMESTAMP,
  INDEX idx_workspace_created (workspace_id, created_at)
);
"#;

/// MongoDB Atlas — collection description (schema-less; for documentation).
pub const MONGO_ATLAS_SCHEMA: &str = r#"
// MongoDB Atlas — no DDL needed. Collections are created automatically on first insert.
// Recommended indexes (run in mongosh or Atlas UI):
//
// db.brainiak_episodes.createIndex({workspace_id: 1, created_at: -1});
// db.brainiak_facts.createIndex({workspace_id: 1});
// db.brainiak_events.createIndex({workspace_id: 1, created_at: -1});
//
// Document shapes match the Rust struct fields (snake_case keys).
"#;

// ---------------------------------------------------------------------------
// Factory function
// ---------------------------------------------------------------------------

/// Create a `Box<dyn SyncProvider>` from a `SyncConfig`.
pub fn create_sync_provider(cfg: &SyncConfig) -> Result<Box<dyn SyncProvider>> {
    match cfg.provider.as_str() {
        "supabase" => Ok(Box::new(SupabaseSync::from_config(cfg)?)),
        "turso" | "libsql" => Ok(Box::new(TursoSync::from_config(cfg)?)),
        "neon" => Ok(Box::new(NeonSync::from_config(cfg)?)),
        "planetscale" => Ok(Box::new(PlanetScaleSync::from_config(cfg)?)),
        "mongo_atlas" | "mongodb" => Ok(Box::new(MongoAtlasSync::from_config(cfg)?)),
        other => Err(anyhow!(
            "unknown sync provider: '{}'\nValid: supabase, turso, neon, planetscale, mongo_atlas",
            other
        )),
    }
}

// ---------------------------------------------------------------------------
// Helper — schema template lookup
// ---------------------------------------------------------------------------

/// Return the schema SQL/JSON for a given provider, for printing to the user.
pub fn schema_template(provider: &str) -> Option<&'static str> {
    match provider {
        "supabase" | "neon" | "postgres" => Some(POSTGRES_SCHEMA_SQL),
        "turso" | "libsql" => Some(TURSO_SCHEMA_SQL),
        "planetscale" => Some(PLANETSCALE_SCHEMA_SQL),
        "mongo_atlas" | "mongodb" => Some(MONGO_ATLAS_SCHEMA),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schema_template_supabase() {
        assert!(schema_template("supabase").is_some());
        assert!(schema_template("neon").is_some());
    }

    #[test]
    fn test_schema_template_turso() {
        assert!(schema_template("turso").is_some());
        assert!(schema_template("libsql").is_some());
    }

    #[test]
    fn test_schema_template_planetscale() {
        let sql = schema_template("planetscale");
        assert!(sql.is_some());
        let sql = sql.unwrap();
        assert!(sql.contains("brainiak_episodes"));
        assert!(sql.contains("brainiak_facts"));
        assert!(sql.contains("brainiak_events"));
        // MySQL-specific types
        assert!(sql.contains("VARCHAR"));
        assert!(sql.contains("DATETIME"));
        assert!(sql.contains("INDEX"));
    }

    #[test]
    fn test_schema_template_mongo_atlas() {
        assert!(schema_template("mongo_atlas").is_some());
        assert!(schema_template("mongodb").is_some());
    }

    #[test]
    fn test_schema_template_unknown() {
        assert!(schema_template("unknown").is_none());
    }

    #[test]
    fn test_create_sync_provider_supabase() {
        let cfg = SyncConfig {
            provider: "supabase".to_string(),
            url: "https://test.supabase.co".to_string(),
            api_key_ref: "env:SUPABASE_KEY".to_string(),
            database_name: "postgres".to_string(),
            conflict_strategy: "last_write_wins".to_string(),
        };
        unsafe {
            std::env::set_var("SUPABASE_KEY", "test-key");
        }
        let provider = create_sync_provider(&cfg);
        assert!(provider.is_ok());
        assert_eq!(provider.unwrap().name(), "supabase");
    }

    #[test]
    fn test_create_sync_provider_planetscale() {
        let cfg = SyncConfig {
            provider: "planetscale".to_string(),
            url: "https://main-test-db.connect.psdb.cloud".to_string(),
            api_key_ref: "env:PLANETSCALE_TOKEN".to_string(),
            database_name: "testdb".to_string(),
            conflict_strategy: "last_write_wins".to_string(),
        };
        unsafe {
            std::env::set_var("PLANETSCALE_TOKEN", "org:token123");
        }
        let provider = create_sync_provider(&cfg);
        assert!(provider.is_ok());
        let provider = provider.unwrap();
        assert_eq!(provider.name(), "planetscale");
    }

    #[test]
    fn test_create_sync_provider_unknown() {
        let cfg = SyncConfig {
            provider: "unknown".to_string(),
            url: "https://example.com".to_string(),
            api_key_ref: "env:UNKNOWN".to_string(),
            database_name: "test".to_string(),
            conflict_strategy: "last_write_wins".to_string(),
        };
        unsafe {
            std::env::set_var("UNKNOWN", "test");
        }
        let provider = create_sync_provider(&cfg);
        assert!(provider.is_err());
        let err = match provider {
            Err(e) => e.to_string(),
            Ok(_) => panic!("expected error"),
        };
        assert!(err.contains("unknown sync provider"));
        assert!(err.contains("planetscale"));
    }
}
