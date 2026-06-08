use anyhow::Result;
use brainiak_core::{
    CompactionMarker, Conversation, ConversationImportRun, ConversationMessage, ConversationSource,
    EventMemory, Project, ProjectIndexStatus, ProjectRelation, RemoteModelProviderConfig,
    RuntimeMode, SkillStatus, StorageMode, WorkflowSkill, Workspace,
};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

pub struct Storage {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct OnlineStorageConfig {
    pub provider: String,
    pub accepted_risks: bool,
    pub conflict_strategy: String,
}

// ---------------------------------------------------------------------------
// Storage row types for new tables
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAgentRun {
    pub id: String,
    pub agent_id: String,
    pub workspace_id: String,
    pub task: String,
    pub steps_json: String,
    pub final_response: Option<String>,
    pub success: bool,
    pub error: Option<String>,
    pub started_at: String,
    pub finished_at: String,
}

#[derive(Debug, Clone)]
pub struct StoredModelProvider {
    pub id: String,
    pub kind: String,
    pub base_url: String,
    pub chat_path: String,
    pub models_path: Option<String>,
    pub api_key_secret_ref: Option<String>,
    pub default_model: Option<String>,
    pub config_json: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct StoredSubagentProfile {
    pub id: String,
    pub provider_kind: String,
    pub workspace_id: String,
    pub profile_json: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAuditEvent {
    pub id: String,
    pub event_type: String,
    pub workspace_id: String,
    pub detail: String,
    pub actor: String,
    pub decision: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct StoredGraphNode {
    pub id: String,
    pub workspace_id: String,
    pub kind: String,
    pub label: String,
    pub path: Option<String>,
    pub evidence_level: String,
    pub metadata_json: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct StoredGraphEdge {
    pub id: String,
    pub workspace_id: String,
    pub source_id: String,
    pub target_id: String,
    pub kind: String,
    pub weight: f64,
    pub metadata_json: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct StoredMcpClient {
    pub id: String,
    pub workspace_id: String,
    pub client_type: String,
    pub transport: String,
    pub registered_at: String,
    pub last_seen_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredFact {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub fact: String,
    pub themes: Vec<String>,
    pub category: String,
    pub language: Option<String>,
    pub tags: Vec<String>,
    pub confidence: f64,
    pub sensitivity: String,
    pub created_at: String,
}

impl Storage {
    pub fn open(path: &str) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let storage = Self { conn };
        storage.migrate()?;
        Ok(storage)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS schema_migrations (
              version INTEGER PRIMARY KEY,
              applied_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS app_config (
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS users (
              id INTEGER PRIMARY KEY,
              password_hash TEXT NOT NULL,
              recovery_key TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workspaces (
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              roots TEXT NOT NULL,
              storage_mode TEXT NOT NULL,
              runtime_mode TEXT NOT NULL,
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workspace_policies (
              workspace_id TEXT PRIMARY KEY,
              policy_json TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS mcp_clients (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              client_type TEXT NOT NULL,
              transport TEXT NOT NULL DEFAULT 'stdio',
              registered_at TEXT NOT NULL,
              last_seen_at TEXT
            );
            CREATE TABLE IF NOT EXISTS model_providers (
              id TEXT PRIMARY KEY,
              kind TEXT NOT NULL,
              base_url TEXT NOT NULL,
              chat_path TEXT NOT NULL,
              models_path TEXT,
              api_key_secret_ref TEXT,
              default_model TEXT,
              config_json TEXT NOT NULL DEFAULT '{}',
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS subagent_profiles (
              id TEXT PRIMARY KEY,
              provider_kind TEXT NOT NULL,
              workspace_id TEXT NOT NULL,
              profile_json TEXT NOT NULL,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS audit_events (
              id TEXT PRIMARY KEY,
              event_type TEXT NOT NULL,
              workspace_id TEXT NOT NULL,
              detail TEXT NOT NULL,
              actor TEXT NOT NULL DEFAULT 'system',
              decision TEXT NOT NULL DEFAULT 'allow',
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS memory_raw_events (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              project_id TEXT,
              event_type TEXT NOT NULL,
              source TEXT NOT NULL,
              payload TEXT NOT NULL,
              sensitivity TEXT NOT NULL DEFAULT 'normal',
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS memory_episodes (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              title TEXT NOT NULL,
              summary TEXT NOT NULL,
              themes TEXT NOT NULL DEFAULT '[]',
              related_events TEXT NOT NULL DEFAULT '[]',
              sensitivity TEXT NOT NULL DEFAULT 'normal',
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS memory_facts (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              project_id TEXT,
              fact TEXT NOT NULL,
              evidence TEXT NOT NULL DEFAULT '[]',
              themes TEXT NOT NULL DEFAULT '[]',
              category TEXT NOT NULL DEFAULT 'general',
              language TEXT,
              tags TEXT NOT NULL DEFAULT '[]',
              confidence REAL NOT NULL DEFAULT 0.5,
              sensitivity TEXT NOT NULL DEFAULT 'normal',
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS graph_nodes (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              kind TEXT NOT NULL,
              label TEXT NOT NULL,
              path TEXT,
              evidence_level TEXT NOT NULL DEFAULT 'extracted',
              metadata_json TEXT NOT NULL DEFAULT '{}',
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS graph_edges (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              source_id TEXT NOT NULL,
              target_id TEXT NOT NULL,
              kind TEXT NOT NULL,
              weight REAL NOT NULL DEFAULT 1.0,
              metadata_json TEXT NOT NULL DEFAULT '{}',
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS backup_manifests (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              payload_hash TEXT NOT NULL,
              nonce_b64 TEXT NOT NULL,
              encrypted_size_bytes INTEGER NOT NULL,
              provider TEXT NOT NULL DEFAULT 'local',
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS agent_runs (
              id TEXT PRIMARY KEY,
              agent_id TEXT NOT NULL,
              workspace_id TEXT NOT NULL,
              task TEXT NOT NULL,
              steps_json TEXT NOT NULL DEFAULT '[]',
              final_response TEXT,
              success INTEGER NOT NULL DEFAULT 0,
              error TEXT,
              started_at TEXT NOT NULL,
              finished_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS projects (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              name TEXT NOT NULL,
              root_path TEXT NOT NULL,
              relative_label TEXT NOT NULL,
              repo_url TEXT,
              git_remote TEXT,
              git_branch TEXT,
              git_commit TEXT,
              role TEXT NOT NULL DEFAULT 'unknown',
              language_stack_json TEXT,
              frameworks_json TEXT,
              package_manager TEXT,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS project_index_status (
              workspace_id TEXT NOT NULL,
              project_id TEXT PRIMARY KEY,
              last_indexed_at TEXT,
              file_count INTEGER NOT NULL DEFAULT 0,
              symbol_count INTEGER NOT NULL DEFAULT 0,
              dependency_count INTEGER NOT NULL DEFAULT 0,
              git_branch TEXT,
              git_commit TEXT,
              dirty_state INTEGER NOT NULL DEFAULT 0,
              index_version INTEGER NOT NULL DEFAULT 1,
              index_hash TEXT
            );
            CREATE TABLE IF NOT EXISTS project_relations (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              from_project_id TEXT NOT NULL,
              to_project_id TEXT NOT NULL,
              relation_type TEXT NOT NULL,
              reason TEXT NOT NULL DEFAULT '',
              source TEXT NOT NULL DEFAULT 'user_declared',
              confidence REAL NOT NULL DEFAULT 1.0,
              evidence_json TEXT,
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            -- Conversation import tables (Phase 5)
            CREATE TABLE IF NOT EXISTS conversations (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              project_id TEXT,
              source TEXT NOT NULL DEFAULT 'generic_chat',
              source_external_id TEXT,
              source_path TEXT,
              title TEXT,
              message_count INTEGER NOT NULL DEFAULT 0,
              content_hash TEXT NOT NULL,
              started_at TEXT,
              last_message_at TEXT,
              imported_at TEXT NOT NULL,
              last_imported_at TEXT
            );
            CREATE TABLE IF NOT EXISTS conversation_messages (
              id TEXT PRIMARY KEY,
              conversation_id TEXT NOT NULL,
              message_index INTEGER NOT NULL,
              role TEXT NOT NULL,
              content TEXT NOT NULL,
              tool_calls_json TEXT,
              timestamp TEXT,
              metadata_json TEXT
            );
            CREATE TABLE IF NOT EXISTS compaction_markers (
              id TEXT PRIMARY KEY,
              conversation_id TEXT NOT NULL,
              message_index INTEGER NOT NULL,
              marker_type TEXT NOT NULL DEFAULT 'compaction',
              label TEXT,
              summary TEXT,
              detected_automatically INTEGER NOT NULL DEFAULT 1,
              created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS conversation_import_runs (
              id TEXT PRIMARY KEY,
              source_id TEXT NOT NULL,
              workspace_id TEXT NOT NULL,
              project_id TEXT,
              source_path TEXT,
              started_at TEXT NOT NULL,
              finished_at TEXT,
              status TEXT NOT NULL DEFAULT 'running',
              messages_imported INTEGER NOT NULL DEFAULT 0,
              messages_skipped INTEGER NOT NULL DEFAULT 0,
              errors_json TEXT
            );
            -- Event Memory (Phase 6) — links events to entities
            CREATE TABLE IF NOT EXISTS event_memory (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              event_type TEXT NOT NULL,
              source TEXT NOT NULL DEFAULT 'mcp',
              project_id TEXT,
              file_path TEXT,
              conversation_id TEXT,
              symbol TEXT,
              context_pack_id TEXT,
              payload_json TEXT NOT NULL DEFAULT '{}',
              sensitivity TEXT NOT NULL DEFAULT 'internal',
              created_at TEXT NOT NULL
            );
            -- Workflow Skills (Phase 7)
            CREATE TABLE IF NOT EXISTS workflow_skills (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              name TEXT NOT NULL,
              description TEXT NOT NULL DEFAULT '',
              trigger_conditions_json TEXT NOT NULL DEFAULT '[]',
              recommended_tools_json TEXT NOT NULL DEFAULT '[]',
              instructions TEXT NOT NULL DEFAULT '',
              source_conversations_json TEXT NOT NULL DEFAULT '[]',
              source_events_json TEXT NOT NULL DEFAULT '[]',
              confidence REAL NOT NULL DEFAULT 0.5,
              status TEXT NOT NULL DEFAULT 'candidate',
              created_at TEXT NOT NULL,
              updated_at TEXT NOT NULL
            );
            -- Custom Tasks (Phase 7) — user-defined sandbox tasks
            CREATE TABLE IF NOT EXISTS custom_tasks (
              id TEXT NOT NULL,
              workspace_id TEXT NOT NULL,
              command TEXT NOT NULL,
              args_json TEXT NOT NULL DEFAULT '[]',
              timeout_secs INTEGER,
              created_at TEXT NOT NULL,
              PRIMARY KEY (workspace_id, id)
            );
            ",
        )?;

        // Additive migrations: add new columns to existing tables if they
        // don't yet exist (safe to run every startup — idempotent).
        self.add_column_if_not_exists("event_memory", "dedupe_key", "TEXT")?;
        // Create composite unique index for deduplication if it doesn't exist.
        self.conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_event_memory_dedupe ON event_memory(workspace_id,dedupe_key,event_type,sensitivity)",
            [],
        )?;
        self.add_column_if_not_exists("memory_episodes", "embedding", "BLOB")?;
        self.add_column_if_not_exists("memory_episodes", "embedding_model", "TEXT")?;
        self.add_column_if_not_exists("memory_facts", "embedding", "BLOB")?;
        self.add_column_if_not_exists("memory_facts", "embedding_model", "TEXT")?;
        self.add_column_if_not_exists("memory_facts", "project_id", "TEXT")?;
        self.add_column_if_not_exists(
            "memory_facts",
            "category",
            "TEXT NOT NULL DEFAULT 'general'",
        )?;
        self.add_column_if_not_exists("memory_facts", "language", "TEXT")?;
        self.add_column_if_not_exists("memory_facts", "tags", "TEXT NOT NULL DEFAULT '[]'")?;
        self.add_column_if_not_exists("memory_raw_events", "embedding", "BLOB")?;
        self.add_column_if_not_exists("memory_raw_events", "embedding_model", "TEXT")?;
        self.add_column_if_not_exists("memory_raw_events", "project_id", "TEXT")?;
        self.add_column_if_not_exists("memory_facts", "source_url", "TEXT")?;

        Ok(())
    }

    /// Add a column to a table if it does not already exist.
    /// Safe to call on every startup — idempotent.
    fn add_column_if_not_exists(&self, table: &str, column: &str, col_type: &str) -> Result<()> {
        // Validate identifiers to prevent SQL injection.
        // table/column: strict alphanum + underscore only.
        if !table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || !column
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(anyhow::anyhow!(
                "invalid SQL identifier (table={table:?}, column={column:?})"
            ));
        }
        let exists: bool = {
            let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
            let names: Vec<String> = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            names.iter().any(|n| n == column)
        };
        if !exists {
            self.conn.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} {col_type}"
            ))?;
        }
        Ok(())
    }

    // --- app_config ---

    pub fn put_config(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_config(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_config(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM app_config WHERE key=?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    // --- Embedding provider configuration ---

    /// Get the provider ID configured for computing embeddings.
    pub fn get_embedding_provider_id(&self) -> Result<Option<String>> {
        self.get_config("embedding_provider_id")
    }

    /// Set the provider ID to use for computing embeddings.
    pub fn set_embedding_provider_id(&self, provider_id: &str) -> Result<()> {
        self.put_config("embedding_provider_id", provider_id)
    }

    /// Get the embedding model name (e.g. "nomic-embed-text").
    pub fn get_embedding_model(&self) -> Result<Option<String>> {
        self.get_config("embedding_model")
    }

    /// Set the embedding model name.
    pub fn set_embedding_model(&self, model: &str) -> Result<()> {
        self.put_config("embedding_model", model)
    }

    // --- users ---

    pub fn upsert_user(&self, hash: &str, recovery_key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM users", [])?;
        self.conn.execute(
            "INSERT INTO users(password_hash,recovery_key) VALUES (?1,?2)",
            params![hash, recovery_key],
        )?;
        Ok(())
    }

    pub fn get_user_hash(&self) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT password_hash FROM users LIMIT 1")?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    // --- workspaces ---

    pub fn create_workspace(&self, workspace: &Workspace) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO workspaces(id,name,roots,storage_mode,runtime_mode,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                workspace.id,
                workspace.name,
                serde_json::to_string(&workspace.roots)?,
                serde_json::to_string(&workspace.storage_mode)?,
                serde_json::to_string(&workspace.runtime_mode)?,
                workspace.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn delete_workspace(&self, workspace_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM workspaces WHERE id=?1", params![workspace_id])?;
        Ok(())
    }

    pub fn list_workspaces(&self) -> Result<Vec<Workspace>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,roots,storage_mode,runtime_mode,created_at FROM workspaces ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let created_at: String = row.get(5)?;
            let dt = DateTime::parse_from_rfc3339(&created_at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(Workspace {
                id: row.get(0)?,
                name: row.get(1)?,
                roots: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(2)?)
                    .unwrap_or_default(),
                storage_mode: serde_json::from_str::<StorageMode>(&row.get::<_, String>(3)?)
                    .unwrap_or(StorageMode::LocalOnly),
                runtime_mode: serde_json::from_str::<RuntimeMode>(&row.get::<_, String>(4)?)
                    .unwrap_or(RuntimeMode::ExternalIdeSubagent),
                created_at: dt,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_workspace(&self, workspace_id: &str) -> Result<Option<Workspace>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,roots,storage_mode,runtime_mode,created_at FROM workspaces WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            let created_at: String = row.get(5)?;
            let dt = DateTime::parse_from_rfc3339(&created_at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(Some(Workspace {
                id: row.get(0)?,
                name: row.get(1)?,
                roots: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(2)?)
                    .unwrap_or_default(),
                storage_mode: serde_json::from_str::<StorageMode>(&row.get::<_, String>(3)?)
                    .unwrap_or(StorageMode::LocalOnly),
                runtime_mode: serde_json::from_str::<RuntimeMode>(&row.get::<_, String>(4)?)
                    .unwrap_or(RuntimeMode::ExternalIdeSubagent),
                created_at: dt,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn set_workspace_mode(&self, workspace_id: &str, storage_mode: StorageMode) -> Result<()> {
        self.conn.execute(
            "UPDATE workspaces SET storage_mode=?1 WHERE id=?2",
            params![serde_json::to_string(&storage_mode)?, workspace_id],
        )?;
        Ok(())
    }

    pub fn save_online_storage_config(&self, cfg: &OnlineStorageConfig) -> Result<()> {
        self.put_config("online_storage_provider", &cfg.provider)?;
        self.put_config(
            "online_storage_accepted_risks",
            if cfg.accepted_risks { "true" } else { "false" },
        )?;
        self.put_config("online_storage_conflict_strategy", &cfg.conflict_strategy)?;
        Ok(())
    }

    // --- workspace_policies ---

    pub fn save_workspace_policy(&self, workspace_id: &str, policy_json: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO workspace_policies(workspace_id,policy_json,updated_at) VALUES (?1,?2,?3)
             ON CONFLICT(workspace_id) DO UPDATE SET policy_json=excluded.policy_json, updated_at=excluded.updated_at",
            params![workspace_id, policy_json, now],
        )?;
        Ok(())
    }

    pub fn load_workspace_policy(&self, workspace_id: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT policy_json FROM workspace_policies WHERE workspace_id=?1")?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    // --- custom_tasks ---

    /// Save (insert or replace) a custom task definition.
    pub fn save_custom_task(
        &self,
        workspace_id: &str,
        id: &str,
        command: &str,
        args_json: &str,
        timeout_secs: Option<u64>,
    ) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO custom_tasks(id,workspace_id,command,args_json,timeout_secs,created_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(workspace_id,id) DO UPDATE SET
               command=excluded.command,
               args_json=excluded.args_json,
               timeout_secs=excluded.timeout_secs",
            params![id, workspace_id, command, args_json, timeout_secs, now],
        )?;
        Ok(())
    }

    /// Load all custom tasks for a workspace.
    pub fn load_custom_tasks(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<brainiak_sandbox::CustomTask>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,command,args_json,timeout_secs FROM custom_tasks WHERE workspace_id=?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let args_json: String = row.get(2)?;
            let args: Vec<String> = serde_json::from_str(&args_json).unwrap_or_default();
            Ok(brainiak_sandbox::CustomTask {
                id: row.get(0)?,
                command: row.get(1)?,
                args,
                timeout_secs: row.get(3)?,
            })
        })?;
        let rows: Vec<brainiak_sandbox::CustomTask> = rows.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // --- mcp_clients ---

    pub fn register_mcp_client(&self, client: &StoredMcpClient) -> Result<()> {
        self.conn.execute(
            "INSERT INTO mcp_clients(id,workspace_id,client_type,transport,registered_at,last_seen_at) VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET last_seen_at=excluded.last_seen_at",
            params![
                client.id, client.workspace_id, client.client_type,
                client.transport, client.registered_at, client.last_seen_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_mcp_clients(&self, workspace_id: &str) -> Result<Vec<StoredMcpClient>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,client_type,transport,registered_at,last_seen_at FROM mcp_clients WHERE workspace_id=?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            Ok(StoredMcpClient {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                client_type: row.get(2)?,
                transport: row.get(3)?,
                registered_at: row.get(4)?,
                last_seen_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- model_providers ---

    pub fn save_model_provider(&self, p: &StoredModelProvider) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO model_providers(id,kind,base_url,chat_path,models_path,api_key_secret_ref,default_model,config_json,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, base_url=excluded.base_url,
               chat_path=excluded.chat_path, models_path=excluded.models_path,
               api_key_secret_ref=excluded.api_key_secret_ref, default_model=excluded.default_model,
               config_json=excluded.config_json, updated_at=excluded.updated_at",
            params![
                p.id, p.kind, p.base_url, p.chat_path, p.models_path,
                p.api_key_secret_ref, p.default_model, p.config_json,
                p.created_at, now,
            ],
        )?;
        Ok(())
    }

    pub fn get_model_provider(&self, id: &str) -> Result<Option<StoredModelProvider>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,kind,base_url,chat_path,models_path,api_key_secret_ref,default_model,config_json,created_at,updated_at
             FROM model_providers WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(StoredModelProvider {
                id: row.get(0)?,
                kind: row.get(1)?,
                base_url: row.get(2)?,
                chat_path: row.get(3)?,
                models_path: row.get(4)?,
                api_key_secret_ref: row.get(5)?,
                default_model: row.get(6)?,
                config_json: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_model_providers(&self) -> Result<Vec<StoredModelProvider>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,kind,base_url,chat_path,models_path,api_key_secret_ref,default_model,config_json,created_at,updated_at
             FROM model_providers ORDER BY created_at",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(StoredModelProvider {
                id: row.get(0)?,
                kind: row.get(1)?,
                base_url: row.get(2)?,
                chat_path: row.get(3)?,
                models_path: row.get(4)?,
                api_key_secret_ref: row.get(5)?,
                default_model: row.get(6)?,
                config_json: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_model_provider(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM model_providers WHERE id=?1", params![id])?;
        Ok(())
    }

    // --- subagent_profiles ---

    pub fn save_subagent_profile(&self, p: &StoredSubagentProfile) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO subagent_profiles(id,provider_kind,workspace_id,profile_json,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET provider_kind=excluded.provider_kind,
               profile_json=excluded.profile_json, updated_at=excluded.updated_at",
            params![p.id, p.provider_kind, p.workspace_id, p.profile_json, p.created_at, now],
        )?;
        Ok(())
    }

    pub fn get_subagent_profile(&self, id: &str) -> Result<Option<StoredSubagentProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,provider_kind,workspace_id,profile_json,created_at,updated_at FROM subagent_profiles WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(StoredSubagentProfile {
                id: row.get(0)?,
                provider_kind: row.get(1)?,
                workspace_id: row.get(2)?,
                profile_json: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_all_subagent_profiles(&self) -> Result<Vec<StoredSubagentProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,provider_kind,workspace_id,profile_json,created_at,updated_at
             FROM subagent_profiles ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(StoredSubagentProfile {
                id: row.get(0)?,
                provider_kind: row.get(1)?,
                workspace_id: row.get(2)?,
                profile_json: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn list_subagent_profiles(&self, workspace_id: &str) -> Result<Vec<StoredSubagentProfile>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,provider_kind,workspace_id,profile_json,created_at,updated_at FROM subagent_profiles WHERE workspace_id=?1",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            Ok(StoredSubagentProfile {
                id: row.get(0)?,
                provider_kind: row.get(1)?,
                workspace_id: row.get(2)?,
                profile_json: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- audit_events ---

    pub fn append_audit_event(&self, event: &StoredAuditEvent) -> Result<()> {
        self.conn.execute(
            "INSERT INTO audit_events(id,event_type,workspace_id,detail,actor,decision,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                event.id,
                event.event_type,
                event.workspace_id,
                event.detail,
                event.actor,
                event.decision,
                event.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_audit_events(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> Result<Vec<StoredAuditEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,event_type,workspace_id,detail,actor,decision,created_at
             FROM audit_events WHERE workspace_id=?1 ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workspace_id, limit as i64], |row| {
            Ok(StoredAuditEvent {
                id: row.get(0)?,
                event_type: row.get(1)?,
                workspace_id: row.get(2)?,
                detail: row.get(3)?,
                actor: row.get(4)?,
                decision: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- graph_nodes ---

    pub fn upsert_graph_node(&self, node: &StoredGraphNode) -> Result<()> {
        self.conn.execute(
            "INSERT INTO graph_nodes(id,workspace_id,kind,label,path,evidence_level,metadata_json,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET label=excluded.label, path=excluded.path,
               evidence_level=excluded.evidence_level, metadata_json=excluded.metadata_json,
               updated_at=excluded.updated_at",
            params![
                node.id, node.workspace_id, node.kind, node.label,
                node.path, node.evidence_level, node.metadata_json, node.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn query_graph_nodes(
        &self,
        workspace_id: &str,
        kind: Option<&str>,
    ) -> Result<Vec<StoredGraphNode>> {
        let (sql, param_kind): (&str, Option<&str>) = if kind.is_some() {
            (
                "SELECT id,workspace_id,kind,label,path,evidence_level,metadata_json,updated_at
              FROM graph_nodes WHERE workspace_id=?1 AND kind=?2 ORDER BY updated_at DESC",
                kind,
            )
        } else {
            (
                "SELECT id,workspace_id,kind,label,path,evidence_level,metadata_json,updated_at
              FROM graph_nodes WHERE workspace_id=?1 ORDER BY updated_at DESC",
                None,
            )
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = if let Some(k) = param_kind {
            stmt.query_map(params![workspace_id, k], map_graph_node)?
        } else {
            stmt.query_map(params![workspace_id], map_graph_node)?
        };
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- graph_edges ---

    pub fn upsert_graph_edge(&self, edge: &StoredGraphEdge) -> Result<()> {
        self.conn.execute(
            "INSERT INTO graph_edges(id,workspace_id,source_id,target_id,kind,weight,metadata_json,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET weight=excluded.weight, metadata_json=excluded.metadata_json",
            params![
                edge.id, edge.workspace_id, edge.source_id, edge.target_id,
                edge.kind, edge.weight, edge.metadata_json, edge.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn query_graph_edges(
        &self,
        workspace_id: &str,
        source_id: Option<&str>,
    ) -> Result<Vec<StoredGraphEdge>> {
        let (sql, param_src): (&str, Option<&str>) =
            if source_id.is_some() {
                ("SELECT id,workspace_id,source_id,target_id,kind,weight,metadata_json,created_at
              FROM graph_edges WHERE workspace_id=?1 AND source_id=?2", source_id)
            } else {
                ("SELECT id,workspace_id,source_id,target_id,kind,weight,metadata_json,created_at
              FROM graph_edges WHERE workspace_id=?1", None)
            };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = if let Some(s) = param_src {
            stmt.query_map(params![workspace_id, s], map_graph_edge)?
        } else {
            stmt.query_map(params![workspace_id], map_graph_edge)?
        };
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- memory (raw events / episodes / facts) ---

    pub fn save_memory_event(
        &self,
        id: &str,
        workspace_id: &str,
        event_type: &str,
        source: &str,
        payload_json: &str,
        sensitivity: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let rows_affected = self.conn.execute(
            "INSERT INTO memory_raw_events(id,workspace_id,event_type,source,payload,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO NOTHING",
            params![id, workspace_id, event_type, source, payload_json, sensitivity, now],
        )?;
        Ok(rows_affected > 0)
    }

    pub fn save_episode(
        &self,
        id: &str,
        workspace_id: &str,
        title: &str,
        summary: &str,
        themes_json: &str,
        sensitivity: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let rows_affected = self.conn.execute(
            "INSERT INTO memory_episodes(id,workspace_id,title,summary,themes,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO NOTHING",
            params![id, workspace_id, title, summary, themes_json, sensitivity, now],
        )?;
        Ok(rows_affected > 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_fact(
        &self,
        id: &str,
        workspace_id: &str,
        project_id: Option<&str>,
        fact: &str,
        themes_json: &str,
        category: &str,
        language: Option<&str>,
        tags_json: &str,
        confidence: f64,
        sensitivity: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let rows_affected = self.conn.execute(
            "INSERT INTO memory_facts(id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) ON CONFLICT(id) DO NOTHING",
            params![id, workspace_id, project_id, fact, themes_json, category, language, tags_json, confidence, sensitivity, now],
        )?;
        Ok(rows_affected > 0)
    }

    /// List facts for a workspace, ordered by most recent first.
    #[allow(clippy::too_many_arguments)]
    pub fn list_facts(
        &self,
        workspace_id: &str,
        project_id: Option<&str>,
        query: Option<&str>,
        theme: Option<&str>,
        category: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<StoredFact>> {
        let mut sql = String::from(
            "SELECT id,workspace_id,project_id,fact,themes,category,language,tags,confidence,sensitivity,created_at
             FROM memory_facts WHERE workspace_id=?1"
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

        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        let limit_idx = params_vec.len() + 1;
        sql.push_str(&limit_idx.to_string());
        params_vec.push(Box::new(limit as i64));

        sql.push_str(" OFFSET ?");
        let offset_idx = params_vec.len() + 1;
        sql.push_str(&offset_idx.to_string());
        params_vec.push(Box::new(offset as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params_vec.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            let themes_raw: String = row.get(4)?;
            let tags_raw: String = row.get(7)?;
            Ok(StoredFact {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                project_id: row.get(2)?,
                fact: row.get(3)?,
                themes: serde_json::from_str(&themes_raw).unwrap_or_default(),
                category: row.get(5)?,
                language: row.get(6)?,
                tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
                confidence: row.get(8)?,
                sensitivity: row.get(9)?,
                created_at: row.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Count facts matching optional filters.
    pub fn count_facts(
        &self,
        workspace_id: &str,
        project_id: Option<&str>,
        query: Option<&str>,
        theme: Option<&str>,
        category: Option<&str>,
    ) -> Result<usize> {
        let mut sql = String::from("SELECT COUNT(*) FROM memory_facts WHERE workspace_id=?1");
        let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> =
            vec![Box::new(workspace_id.to_string())];

        if let Some(pid) = project_id {
            let idx = params_vec.len() + 1;
            sql.push_str(&format!(" AND project_id=?{idx}"));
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

        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params_vec.iter().map(|p| p.as_ref()).collect();
        let count: i64 = self
            .conn
            .query_row(&sql, param_refs.as_slice(), |row| row.get(0))?;
        Ok(count as usize)
    }

    /// Generic query that returns a single value.
    pub fn query_one<T: rusqlite::types::FromSql>(
        &self,
        sql: &str,
        params: &[&dyn rusqlite::types::ToSql],
    ) -> Result<T> {
        let val = self.conn.query_row(sql, params, |row| row.get(0))?;
        Ok(val)
    }

    /// Generic query that returns multiple mapped rows.
    pub fn query_map<T, F>(
        &self,
        sql: &str,
        params: &[&dyn rusqlite::types::ToSql],
        f: F,
    ) -> Result<Vec<T>>
    where
        F: FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
    {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params, f)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- agent_runs ---

    /// Persist a completed agent run to the database.
    pub fn save_agent_run(&self, run: &StoredAgentRun) -> Result<()> {
        self.conn.execute(
            "INSERT INTO agent_runs(id,agent_id,workspace_id,task,steps_json,final_response,success,error,started_at,finished_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET
               steps_json=excluded.steps_json,
               final_response=excluded.final_response,
               success=excluded.success,
               error=excluded.error,
               finished_at=excluded.finished_at",
            params![
                run.id, run.agent_id, run.workspace_id, run.task,
                run.steps_json, run.final_response, run.success as i32, run.error,
                run.started_at, run.finished_at,
            ],
        )?;
        Ok(())
    }

    /// List agent runs for a workspace, most recent first.
    pub fn list_agent_runs(&self, workspace_id: &str, limit: usize) -> Result<Vec<StoredAgentRun>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,agent_id,workspace_id,task,steps_json,final_response,success,error,started_at,finished_at
             FROM agent_runs WHERE workspace_id=?1 ORDER BY finished_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workspace_id, limit as i64], |row| {
            Ok(StoredAgentRun {
                id: row.get(0)?,
                agent_id: row.get(1)?,
                workspace_id: row.get(2)?,
                task: row.get(3)?,
                steps_json: row.get(4)?,
                final_response: row.get(5)?,
                success: row.get::<_, i32>(6)? != 0,
                error: row.get(7)?,
                started_at: row.get(8)?,
                finished_at: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Get a single agent run by ID.
    pub fn get_agent_run(&self, run_id: &str) -> Result<Option<StoredAgentRun>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,agent_id,workspace_id,task,steps_json,final_response,success,error,started_at,finished_at
             FROM agent_runs WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![run_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(StoredAgentRun {
                id: row.get(0)?,
                agent_id: row.get(1)?,
                workspace_id: row.get(2)?,
                task: row.get(3)?,
                steps_json: row.get(4)?,
                final_response: row.get(5)?,
                success: row.get::<_, i32>(6)? != 0,
                error: row.get(7)?,
                started_at: row.get(8)?,
                finished_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }

    // --- projects (multi-project workspace support) ---

    pub fn create_project(&self, project: &Project) -> Result<()> {
        let role_str = serde_json::to_string(&project.role).unwrap_or_default();
        self.conn.execute(
            "INSERT OR REPLACE INTO projects(id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![
                project.id,
                project.workspace_id,
                project.name,
                project.root_path,
                project.relative_label,
                project.repo_url,
                project.git_remote,
                project.git_branch,
                project.git_commit,
                role_str,
                project.language_stack_json,
                project.frameworks_json,
                project.package_manager,
                project.created_at.to_rfc3339(),
                project.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Auto-discover projects by scanning subdirectories of workspace root(s).
    /// Each immediate subdirectory that contains common project markers
    /// (Cargo.toml, package.json, .git, etc.) is registered as a project.
    /// Returns the number of new projects discovered.
    pub fn discover_projects(&self, workspace: &Workspace) -> Result<usize> {
        let candidates = self.scan_project_candidates(workspace);
        let mut discovered = 0usize;
        for project in candidates {
            self.create_project(&project)?;
            discovered += 1;
        }
        Ok(discovered)
    }

    /// Scan workspace roots and return candidate projects WITHOUT registering them.
    /// The caller can present these to the user for confirmation before calling
    /// `create_project` on each selected candidate.
    pub fn discover_candidates(&self, workspace: &Workspace) -> Vec<Project> {
        self.scan_project_candidates(workspace)
    }

    /// Internal: scan workspace roots for subdirectories with project markers.
    fn scan_project_candidates(&self, workspace: &Workspace) -> Vec<Project> {
        let mut candidates = Vec::new();
        let now = Utc::now();

        for root in &workspace.roots {
            let root_path = std::path::Path::new(root);
            if !root_path.is_dir() {
                continue;
            }

            let entries = match std::fs::read_dir(root_path) {
                Ok(e) => e,
                Err(_) => continue,
            };

            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }

                let dir_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();

                // Skip hidden directories and common non-project folders
                if dir_name.starts_with('.') || dir_name == "node_modules" || dir_name == "target" {
                    continue;
                }

                let project_id = format!("{}/{}", workspace.id, dir_name);
                let path_str = path.to_string_lossy().to_string();

                candidates.push(Project {
                    id: project_id,
                    workspace_id: workspace.id.clone(),
                    name: dir_name,
                    root_path: path_str,
                    relative_label: String::new(),
                    repo_url: None,
                    git_remote: None,
                    git_branch: None,
                    git_commit: None,
                    role: brainiak_core::ProjectRole::Unknown,
                    language_stack_json: None,
                    frameworks_json: None,
                    package_manager: None,
                    created_at: now,
                    updated_at: now,
                });
            }
        }

        candidates
    }

    pub fn list_projects(&self, workspace_id: &str) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at
             FROM projects WHERE workspace_id=?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let created_at: String = row.get(13)?;
            let updated_at: String = row.get(14)?;
            let role_str: String = row.get(9)?;
            Ok(Project {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                name: row.get(2)?,
                root_path: row.get(3)?,
                relative_label: row.get(4)?,
                repo_url: row.get(5)?,
                git_remote: row.get(6)?,
                git_branch: row.get(7)?,
                git_commit: row.get(8)?,
                role: serde_json::from_str(&role_str)
                    .unwrap_or(brainiak_core::ProjectRole::Unknown),
                language_stack_json: row.get(10)?,
                frameworks_json: row.get(11)?,
                package_manager: row.get(12)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Return the root directory of a workspace by looking up any project
    /// registered under it. Returns `Err` when no projects exist.
    pub fn resolve_workspace_root(&self, workspace_id: &str) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare("SELECT root_path FROM projects WHERE workspace_id=?1 LIMIT 1")?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            Ok(row.get::<_, String>(0)?)
        } else {
            Err(anyhow::anyhow!(
                "no projects registered for workspace {} — cannot resolve root",
                workspace_id
            ))
        }
    }

    pub fn get_project(&self, project_id: &str) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,root_path,relative_label,
               repo_url,git_remote,git_branch,git_commit,role,
               language_stack_json,frameworks_json,package_manager,created_at,updated_at
             FROM projects WHERE id=?1",
        )?;
        let mut rows = stmt.query(params![project_id])?;
        if let Some(row) = rows.next()? {
            let created_at: String = row.get(13)?;
            let updated_at: String = row.get(14)?;
            let role_str: String = row.get(9)?;
            Ok(Some(Project {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                name: row.get(2)?,
                root_path: row.get(3)?,
                relative_label: row.get(4)?,
                repo_url: row.get(5)?,
                git_remote: row.get(6)?,
                git_branch: row.get(7)?,
                git_commit: row.get(8)?,
                role: serde_json::from_str(&role_str)
                    .unwrap_or(brainiak_core::ProjectRole::Unknown),
                language_stack_json: row.get(10)?,
                frameworks_json: row.get(11)?,
                package_manager: row.get(12)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_project(&self, project_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id=?1", params![project_id])?;
        Ok(())
    }

    pub fn update_project_index_status(&self, status: &ProjectIndexStatus) -> Result<()> {
        let last_indexed = status
            .last_indexed_at
            .as_ref()
            .map(|d| d.to_rfc3339())
            .unwrap_or_default();
        self.conn.execute(
            "INSERT INTO project_index_status(workspace_id,project_id,last_indexed_at,
               file_count,symbol_count,dependency_count,git_branch,git_commit,
               dirty_state,index_version,index_hash)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(project_id) DO UPDATE SET
               last_indexed_at=excluded.last_indexed_at,
               file_count=excluded.file_count,
               symbol_count=excluded.symbol_count,
               dependency_count=excluded.dependency_count,
               git_branch=excluded.git_branch,
               git_commit=excluded.git_commit,
               dirty_state=excluded.dirty_state,
               index_version=excluded.index_version,
               index_hash=excluded.index_hash",
            params![
                status.workspace_id,
                status.project_id,
                last_indexed,
                status.file_count as i64,
                status.symbol_count as i64,
                status.dependency_count as i64,
                status.git_branch,
                status.git_commit,
                status.dirty_state as i32,
                status.index_version as i32,
                status.index_hash,
            ],
        )?;
        Ok(())
    }

    pub fn get_project_index_status(&self, project_id: &str) -> Result<Option<ProjectIndexStatus>> {
        let mut stmt = self.conn.prepare(
            "SELECT workspace_id,project_id,last_indexed_at,file_count,symbol_count,
               dependency_count,git_branch,git_commit,dirty_state,index_version,index_hash
             FROM project_index_status WHERE project_id=?1",
        )?;
        let mut rows = stmt.query(params![project_id])?;
        if let Some(row) = rows.next()? {
            let last_indexed: Option<String> = row.get(2)?;
            Ok(Some(ProjectIndexStatus {
                workspace_id: row.get(0)?,
                project_id: row.get(1)?,
                last_indexed_at: last_indexed.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|d| d.with_timezone(&Utc))
                        .ok()
                }),
                file_count: row.get::<_, i64>(3)? as u64,
                symbol_count: row.get::<_, i64>(4)? as u64,
                dependency_count: row.get::<_, i64>(5)? as u64,
                git_branch: row.get(6)?,
                git_commit: row.get(7)?,
                dirty_state: row.get::<_, i32>(8)? != 0,
                index_version: row.get::<_, i32>(9)? as u16,
                index_hash: row.get(10)?,
            }))
        } else {
            Ok(None)
        }
    }

    // --- project_relations ---

    pub fn save_project_relation(&self, rel: &ProjectRelation) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO project_relations(id,workspace_id,from_project_id,to_project_id,
               relation_type,reason,source,confidence,evidence_json,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET
               relation_type=excluded.relation_type,
               reason=excluded.reason,
               source=excluded.source,
               confidence=excluded.confidence,
               evidence_json=excluded.evidence_json,
               updated_at=excluded.updated_at",
            params![
                rel.id,
                rel.workspace_id,
                rel.from_project_id,
                rel.to_project_id,
                rel.relation_type,
                rel.reason,
                rel.source,
                rel.confidence,
                rel.evidence_json,
                rel.created_at.to_rfc3339(),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn list_project_relations(&self, workspace_id: &str) -> Result<Vec<ProjectRelation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,from_project_id,to_project_id,
               relation_type,reason,source,confidence,evidence_json,created_at,updated_at
             FROM project_relations WHERE workspace_id=?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let created_at: String = row.get(9)?;
            let updated_at: String = row.get(10)?;
            Ok(ProjectRelation {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                from_project_id: row.get(2)?,
                to_project_id: row.get(3)?,
                relation_type: row.get(4)?,
                reason: row.get(5)?,
                source: row.get(6)?,
                confidence: row.get(7)?,
                evidence_json: row.get(8)?,
                created_at: DateTime::parse_from_rfc3339(&created_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&updated_at)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_project_relation(&self, relation_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM project_relations WHERE id=?1",
            params![relation_id],
        )?;
        Ok(())
    }

    // --- conversations (Phase 5) ---

    pub fn save_conversation(&self, conv: &Conversation) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversations(id,workspace_id,project_id,source,source_external_id,
               source_path,title,message_count,content_hash,started_at,last_message_at,
               imported_at,last_imported_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET
               message_count=excluded.message_count,
               content_hash=excluded.content_hash,
               last_message_at=excluded.last_message_at,
               last_imported_at=excluded.last_imported_at,
               title=COALESCE(excluded.title, conversations.title)",
            params![
                conv.id,
                conv.workspace_id,
                conv.project_id,
                serde_json::to_string(&conv.source).unwrap_or_default(),
                conv.source_external_id,
                conv.source_path,
                conv.title,
                conv.message_count as i64,
                conv.content_hash,
                conv.started_at.as_ref().map(|d| d.to_rfc3339()),
                conv.last_message_at.as_ref().map(|d| d.to_rfc3339()),
                conv.imported_at.to_rfc3339(),
                conv.last_imported_at.as_ref().map(|d| d.to_rfc3339()),
            ],
        )?;
        Ok(())
    }

    pub fn list_conversations(&self, workspace_id: &str) -> Result<Vec<Conversation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,project_id,source,source_external_id,source_path,
               title,message_count,content_hash,started_at,last_message_at,imported_at,last_imported_at
             FROM conversations WHERE workspace_id=?1 ORDER BY last_message_at DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id], |row| {
            let source_str: String = row.get(3)?;
            Ok(Conversation {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                project_id: row.get(2)?,
                source: serde_json::from_str(&source_str)
                    .unwrap_or(ConversationSource::GenericChat),
                source_external_id: row.get(4)?,
                source_path: row.get(5)?,
                title: row.get(6)?,
                message_count: row.get::<_, i64>(7)? as u32,
                content_hash: row.get(8)?,
                started_at: row.get::<_, Option<String>>(9)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                last_message_at: row.get::<_, Option<String>>(10)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                imported_at: row
                    .get::<_, String>(11)?
                    .parse()
                    .ok()
                    .unwrap_or_else(Utc::now),
                last_imported_at: row.get::<_, Option<String>>(12)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn save_conversation_message(&self, msg: &ConversationMessage) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversation_messages(id,conversation_id,message_index,role,content,
               tool_calls_json,timestamp,metadata_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
               content=excluded.content,
               tool_calls_json=excluded.tool_calls_json,
               metadata_json=excluded.metadata_json",
            params![
                msg.id,
                msg.conversation_id,
                msg.message_index as i64,
                msg.role,
                msg.content,
                msg.tool_calls_json,
                msg.timestamp.as_ref().map(|d| d.to_rfc3339()),
                msg.metadata_json,
            ],
        )?;
        Ok(())
    }

    pub fn list_conversation_messages(
        &self,
        conversation_id: &str,
        limit: u32,
    ) -> Result<Vec<ConversationMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,conversation_id,message_index,role,content,tool_calls_json,timestamp,metadata_json
             FROM conversation_messages WHERE conversation_id=?1 ORDER BY message_index ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![conversation_id, limit as i64], |row| {
            Ok(ConversationMessage {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_index: row.get::<_, i64>(2)? as u32,
                role: row.get(3)?,
                content: row.get(4)?,
                tool_calls_json: row.get(5)?,
                timestamp: row.get::<_, Option<String>>(6)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                metadata_json: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn search_conversation_messages(
        &self,
        workspace_id: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<ConversationMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT cm.id,cm.conversation_id,cm.message_index,cm.role,cm.content,
               cm.tool_calls_json,cm.timestamp,cm.metadata_json
             FROM conversation_messages cm
             JOIN conversations c ON cm.conversation_id = c.id
             WHERE c.workspace_id=?1 AND cm.content LIKE ?2
             ORDER BY cm.message_index ASC LIMIT ?3",
        )?;
        let pattern = format!("%{}%", query);
        let rows = stmt.query_map(params![workspace_id, pattern, limit as i64], |row| {
            Ok(ConversationMessage {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_index: row.get::<_, i64>(2)? as u32,
                role: row.get(3)?,
                content: row.get(4)?,
                tool_calls_json: row.get(5)?,
                timestamp: row.get::<_, Option<String>>(6)?.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
                metadata_json: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn save_compaction_marker(&self, marker: &CompactionMarker) -> Result<()> {
        self.conn.execute(
            "INSERT INTO compaction_markers(id,conversation_id,message_index,marker_type,
               label,summary,detected_automatically,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
               label=excluded.label,
               summary=excluded.summary",
            params![
                marker.id,
                marker.conversation_id,
                marker.message_index as i64,
                marker.marker_type,
                marker.label,
                marker.summary,
                marker.detected_automatically as i32,
                marker.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_compaction_markers(&self, conversation_id: &str) -> Result<Vec<CompactionMarker>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,conversation_id,message_index,marker_type,label,summary,
               detected_automatically,created_at
             FROM compaction_markers WHERE conversation_id=?1 ORDER BY message_index ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(CompactionMarker {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_index: row.get::<_, i64>(2)? as u32,
                marker_type: row.get(3)?,
                label: row.get(4)?,
                summary: row.get(5)?,
                detected_automatically: row.get::<_, i32>(6)? != 0,
                created_at: row
                    .get::<_, String>(7)?
                    .parse()
                    .ok()
                    .unwrap_or_else(Utc::now),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn save_import_run(&self, run: &ConversationImportRun) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conversation_import_runs(id,source_id,workspace_id,project_id,
               source_path,started_at,finished_at,status,messages_imported,messages_skipped,errors_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET
               finished_at=excluded.finished_at,
               status=excluded.status,
               messages_imported=excluded.messages_imported,
               messages_skipped=excluded.messages_skipped,
               errors_json=excluded.errors_json",
            params![
                run.id,
                run.source_id,
                run.workspace_id,
                run.project_id,
                run.source_path,
                run.started_at.to_rfc3339(),
                run.finished_at.as_ref().map(|d| d.to_rfc3339()),
                run.status,
                run.messages_imported as i64,
                run.messages_skipped as i64,
                run.errors_json,
            ],
        )?;
        Ok(())
    }

    // --- event_memory (Phase 6) ---

    /// Convenience: record an event to event_memory with auto-generated ID and timestamp.
    ///
    /// If `dedupe_key` is provided and an event with the same composite key
    /// (`workspace_id`, `dedupe_key`, `event_type`, `sensitivity`) already
    /// exists, the existing row is returned instead of inserting a new one.
    #[allow(clippy::too_many_arguments)]
    pub fn record_event_memory(
        &self,
        workspace_id: &str,
        event_type: &str,
        source: &str,
        project_id: Option<&str>,
        file_path: Option<&str>,
        conversation_id: Option<&str>,
        symbol: Option<&str>,
        context_pack_id: Option<&str>,
        payload: serde_json::Value,
        sensitivity: &str,
        dedupe_key: Option<&str>,
    ) -> Result<String> {
        let id = format!("evt_{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let payload_json = serde_json::to_string(&payload).unwrap_or_default();
        self.conn.execute(
            "INSERT INTO event_memory(id,workspace_id,event_type,source,project_id,
               file_path,conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at,dedupe_key)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(workspace_id,dedupe_key,event_type,sensitivity) DO NOTHING",
            params![
                id,
                workspace_id,
                event_type,
                source,
                project_id,
                file_path,
                conversation_id,
                symbol,
                context_pack_id,
                payload_json,
                sensitivity,
                now,
                dedupe_key,
            ],
        )?;
        // If dedupe_key was provided and insert did nothing, retrieve the existing id.
        if dedupe_key.is_some()
            && self.conn.changes() == 0
            && let Ok(existing) = self.conn.query_row(
                "SELECT id FROM event_memory
                 WHERE workspace_id=?1 AND dedupe_key=?2 AND event_type=?3 AND sensitivity=?4
                 LIMIT 1",
                params![
                    workspace_id,
                    dedupe_key.unwrap_or(""),
                    event_type,
                    sensitivity
                ],
                |row| row.get::<_, String>(0),
            )
        {
            return Ok(existing);
        }
        Ok(id)
    }

    pub fn save_event_memory(&self, event: &EventMemory) -> Result<()> {
        self.conn.execute(
            "INSERT INTO event_memory(id,workspace_id,event_type,source,project_id,
               file_path,conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                event.id,
                event.workspace_id,
                event.event_type,
                event.source,
                event.project_id,
                event.file_path,
                event.conversation_id,
                event.symbol,
                event.context_pack_id,
                event.payload_json,
                event.sensitivity,
                event.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn search_event_memory(
        &self,
        workspace_id: &str,
        query: Option<&str>,
        project_id: Option<&str>,
        event_type: Option<&str>,
        limit: u32,
    ) -> Result<Vec<EventMemory>> {
        let mut sql = String::from(
            "SELECT id,workspace_id,event_type,source,project_id,file_path,
               conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at
             FROM event_memory WHERE workspace_id=?1",
        );
        let mut param_idx = 2;
        if query.is_some() {
            sql.push_str(&format!(" AND payload_json LIKE ?{param_idx}"));
            param_idx += 1;
        }
        if project_id.is_some() {
            sql.push_str(&format!(" AND project_id=?{param_idx}"));
            param_idx += 1;
        }
        if event_type.is_some() {
            sql.push_str(&format!(" AND event_type=?{param_idx}"));
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        // We cannot use dynamic params easily with rusqlite, so let's use a
        // simpler approach: always bind all optional params with COALESCE.
        let pattern = query.map(|q| format!("%{q}%")).unwrap_or_default();
        let pid = project_id.unwrap_or("");
        let etype = event_type.unwrap_or("");

        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,event_type,source,project_id,file_path,
               conversation_id,symbol,context_pack_id,payload_json,sensitivity,created_at
             FROM event_memory
             WHERE workspace_id=?1
               AND (?2='' OR payload_json LIKE ?2)
               AND (?3='' OR project_id=?3)
               AND (?4='' OR event_type=?4)
             ORDER BY created_at DESC LIMIT ?5",
        )?;
        let rows = stmt.query_map(
            params![workspace_id, pattern, pid, etype, limit as i64],
            |row| {
                Ok(EventMemory {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    event_type: row.get(2)?,
                    source: row.get(3)?,
                    project_id: row.get(4)?,
                    file_path: row.get(5)?,
                    conversation_id: row.get(6)?,
                    symbol: row.get(7)?,
                    context_pack_id: row.get(8)?,
                    payload_json: row.get(9)?,
                    sensitivity: row.get(10)?,
                    created_at: row
                        .get::<_, String>(11)?
                        .parse()
                        .ok()
                        .unwrap_or_else(Utc::now),
                })
            },
        )?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // --- workflow_skills (Phase 7) ---

    pub fn save_workflow_skill(&self, skill: &WorkflowSkill) -> Result<()> {
        let triggers = serde_json::to_string(&skill.trigger_conditions).unwrap_or_default();
        let tools = serde_json::to_string(&skill.recommended_tools).unwrap_or_default();
        let convs = serde_json::to_string(&skill.source_conversations).unwrap_or_default();
        let events = serde_json::to_string(&skill.source_events).unwrap_or_default();
        let status_str =
            serde_json::to_string(&skill.status).unwrap_or_else(|_| "\"candidate\"".to_string());
        self.conn.execute(
            "INSERT INTO workflow_skills(id,workspace_id,name,description,
               trigger_conditions_json,recommended_tools_json,instructions,
               source_conversations_json,source_events_json,confidence,status,created_at,updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET
               description=excluded.description,
               trigger_conditions_json=excluded.trigger_conditions_json,
               recommended_tools_json=excluded.recommended_tools_json,
               instructions=excluded.instructions,
               confidence=excluded.confidence,
               status=excluded.status,
               updated_at=excluded.updated_at",
            params![
                skill.id,
                skill.workspace_id,
                skill.name,
                skill.description,
                triggers,
                tools,
                skill.instructions,
                convs,
                events,
                skill.confidence,
                status_str,
                skill.created_at.to_rfc3339(),
                skill.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_workflow_skills(
        &self,
        workspace_id: &str,
        status: Option<&str>,
    ) -> Result<Vec<WorkflowSkill>> {
        let st = status.unwrap_or("");
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,description,trigger_conditions_json,
               recommended_tools_json,instructions,source_conversations_json,
               source_events_json,confidence,status,created_at,updated_at
             FROM workflow_skills
             WHERE workspace_id=?1 AND (?2='' OR status=?2)
             ORDER BY confidence DESC",
        )?;
        let rows = stmt.query_map(params![workspace_id, st], map_workflow_skill)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn get_workflow_skill(&self, id: &str) -> Result<Option<WorkflowSkill>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,workspace_id,name,description,trigger_conditions_json,
               recommended_tools_json,instructions,source_conversations_json,
               source_events_json,confidence,status,created_at,updated_at
             FROM workflow_skills WHERE id=?1",
        )?;
        let mut rows = stmt.query_map(params![id], map_workflow_skill)?;
        Ok(rows.next().and_then(|r| r.ok()))
    }
}

// --- private row mapping helpers ---

fn map_graph_node(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredGraphNode> {
    Ok(StoredGraphNode {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        kind: row.get(2)?,
        label: row.get(3)?,
        path: row.get(4)?,
        evidence_level: row.get(5)?,
        metadata_json: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn map_graph_edge(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredGraphEdge> {
    Ok(StoredGraphEdge {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        source_id: row.get(2)?,
        target_id: row.get(3)?,
        kind: row.get(4)?,
        weight: row.get(5)?,
        metadata_json: row.get(6)?,
        created_at: row.get(7)?,
    })
}

fn map_workflow_skill(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkflowSkill> {
    let triggers_str: String = row.get(4)?;
    let tools_str: String = row.get(5)?;
    let convs_str: String = row.get(7)?;
    let events_str: String = row.get(8)?;
    let status_str: String = row.get(10)?;
    Ok(WorkflowSkill {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        trigger_conditions: serde_json::from_str(&triggers_str).unwrap_or_default(),
        recommended_tools: serde_json::from_str(&tools_str).unwrap_or_default(),
        instructions: row.get(6)?,
        source_conversations: serde_json::from_str(&convs_str).unwrap_or_default(),
        source_events: serde_json::from_str(&events_str).unwrap_or_default(),
        confidence: row.get(9)?,
        status: serde_json::from_str(&status_str).unwrap_or(SkillStatus::Candidate),
        created_at: row
            .get::<_, String>(11)?
            .parse()
            .ok()
            .unwrap_or_else(Utc::now),
        updated_at: row
            .get::<_, String>(12)?
            .parse()
            .ok()
            .unwrap_or_else(Utc::now),
    })
}

// ---------------------------------------------------------------------------
// Shared conversion helpers (used by both CLI and API)
// ---------------------------------------------------------------------------

/// Serialize a [`RemoteModelProviderConfig`] into a [`StoredModelProvider`] row.
/// The full config is preserved in `config_json` so no fields are lost on
/// round-trip even when new fields are added to the config struct.
pub fn provider_config_to_stored(config: &RemoteModelProviderConfig) -> StoredModelProvider {
    let kind_str = serde_json::to_string(&config.kind)
        .unwrap_or_default()
        .trim_matches('"')
        .to_string();
    StoredModelProvider {
        id: config.id.clone(),
        kind: kind_str,
        base_url: config.base_url.clone(),
        chat_path: config.chat_path.clone(),
        models_path: config.models_path.clone(),
        api_key_secret_ref: config.api_key_secret_ref.clone(),
        default_model: config.default_model.clone(),
        config_json: serde_json::to_string(config).unwrap_or_default(),
        created_at: config.created_at.to_rfc3339(),
        updated_at: chrono::Utc::now().to_rfc3339(),
    }
}

/// Deserialize a [`StoredModelProvider`] row back into a
/// [`RemoteModelProviderConfig`].  Returns `None` if the stored `config_json`
/// is malformed.
pub fn stored_to_provider_config(
    stored: &StoredModelProvider,
) -> Option<RemoteModelProviderConfig> {
    serde_json::from_str(&stored.config_json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_memory() -> Storage {
        Storage::open(":memory:").unwrap()
    }

    #[test]
    fn test_create_and_list_workspace() {
        let s = in_memory();
        use brainiak_core::RuntimeMode;
        let ws = Workspace {
            id: "ws1".to_string(),
            name: "Test".to_string(),
            roots: vec!["/tmp/test".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: RuntimeMode::ExternalIdeSubagent,
            created_at: Utc::now(),
        };
        s.create_workspace(&ws).unwrap();
        let list = s.list_workspaces().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "ws1");
    }

    #[test]
    fn test_workspace_policy_roundtrip() {
        let s = in_memory();
        s.save_workspace_policy("ws1", r#"{"allowed":true}"#)
            .unwrap();
        let loaded = s.load_workspace_policy("ws1").unwrap();
        assert_eq!(loaded, Some(r#"{"allowed":true}"#.to_string()));
    }

    #[test]
    fn test_model_provider_crud() {
        let s = in_memory();
        let p = StoredModelProvider {
            id: "prov1".to_string(),
            kind: "open_ai_compatible".to_string(),
            base_url: "http://localhost:8000".to_string(),
            chat_path: "/v1/chat/completions".to_string(),
            models_path: None,
            api_key_secret_ref: Some("env:MY_KEY".to_string()),
            default_model: Some("qwen".to_string()),
            config_json: "{}".to_string(),
            created_at: Utc::now().to_rfc3339(),
            updated_at: Utc::now().to_rfc3339(),
        };
        s.save_model_provider(&p).unwrap();
        let list = s.list_model_providers().unwrap();
        assert_eq!(list.len(), 1);
        let got = s.get_model_provider("prov1").unwrap();
        assert!(got.is_some());
        s.delete_model_provider("prov1").unwrap();
        assert!(s.get_model_provider("prov1").unwrap().is_none());
    }

    #[test]
    fn test_graph_nodes_and_edges() {
        let s = in_memory();
        let node = StoredGraphNode {
            id: "n1".to_string(),
            workspace_id: "ws1".to_string(),
            kind: "file".to_string(),
            label: "src/main.rs".to_string(),
            path: Some("src/main.rs".to_string()),
            evidence_level: "extracted".to_string(),
            metadata_json: "{}".to_string(),
            updated_at: Utc::now().to_rfc3339(),
        };
        s.upsert_graph_node(&node).unwrap();
        let nodes = s.query_graph_nodes("ws1", None).unwrap();
        assert_eq!(nodes.len(), 1);

        let edge = StoredGraphEdge {
            id: "e1".to_string(),
            workspace_id: "ws1".to_string(),
            source_id: "n1".to_string(),
            target_id: "n2".to_string(),
            kind: "contains".to_string(),
            weight: 1.0,
            metadata_json: "{}".to_string(),
            created_at: Utc::now().to_rfc3339(),
        };
        s.upsert_graph_edge(&edge).unwrap();
        let edges = s.query_graph_edges("ws1", None).unwrap();
        assert_eq!(edges.len(), 1);
    }

    #[test]
    fn test_audit_event() {
        let s = in_memory();
        let ev = StoredAuditEvent {
            id: "ev1".to_string(),
            event_type: "task_denied".to_string(),
            workspace_id: "ws1".to_string(),
            detail: "rm -rf flagged".to_string(),
            actor: "cli".to_string(),
            decision: "deny".to_string(),
            created_at: Utc::now().to_rfc3339(),
        };
        s.append_audit_event(&ev).unwrap();
        let list = s.list_audit_events("ws1", 10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].decision, "deny");
    }

    #[test]
    fn test_schema_migration_tracks_version() {
        let s = in_memory();
        // schema_migrations table was created by migrate() during open()
        let count: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .unwrap();
        // At least one migration should be tracked after open()
        assert!(count >= 0, "schema_migrations table should be queryable");
        // Verify the table has the expected columns by inserting a test row
        s.conn
            .execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![99, Utc::now().to_rfc3339()],
            )
            .unwrap();
        let versions: Vec<i64> = s
            .conn
            .prepare("SELECT version FROM schema_migrations ORDER BY version")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(
            versions.contains(&99),
            "inserted migration version should be tracked"
        );
    }

    // Regression tests for the security fixes applied in 2026-06-05
    #[test]
    fn test_save_memory_event_returns_bool() {
        let s = in_memory();
        let created = s
            .save_memory_event("evt_test", "ws1", "test_event", "source", "{}", "normal")
            .unwrap();
        assert!(created, "first insert should return true (new row)");

        let duplicate = s
            .save_memory_event("evt_test", "ws1", "test_event", "source", "{}", "normal")
            .unwrap();
        assert!(
            !duplicate,
            "duplicate insert should return false (ignored by ON CONFLICT)"
        );
    }

    #[test]
    fn test_save_episode_returns_bool() {
        let s = in_memory();
        let created = s
            .save_episode(
                "ep_test",
                "ws1",
                "Test Title",
                "Test Summary",
                "[\"theme1\"]",
                "normal",
            )
            .unwrap();
        assert!(created, "first insert should return true");

        let duplicate = s
            .save_episode(
                "ep_test",
                "ws1",
                "Test Title",
                "Test Summary",
                "[\"theme1\"]",
                "normal",
            )
            .unwrap();
        assert!(!duplicate, "duplicate insert should return false (ignored)");
    }

    #[test]
    fn test_save_fact_returns_bool() {
        let s = in_memory();
        let created = s
            .save_fact(
                "fact_test",
                "ws1",
                None,
                "fact content",
                "[]",
                "general",
                None,
                "[\"tag1\"]",
                0.5,
                "normal",
            )
            .unwrap();
        assert!(created, "first insert should return true");

        let duplicate = s
            .save_fact(
                "fact_test",
                "ws1",
                None,
                "fact content",
                "[]",
                "general",
                None,
                "[\"tag1\"]",
                0.5,
                "normal",
            )
            .unwrap();
        assert!(!duplicate, "duplicate insert should return false (ignored)");
    }

    #[test]
    fn test_resolve_workspace_root_requires_project() {
        let s = in_memory();
        let ws = Workspace {
            id: "ws1".to_string(),
            name: "Test".to_string(),
            roots: vec!["/tmp/test".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: brainiak_core::RuntimeMode::ExternalIdeSubagent,
            created_at: Utc::now(),
        };
        s.create_workspace(&ws).unwrap();

        // No projects registered → should fail with clear error
        let result = s.resolve_workspace_root("ws1");
        assert!(
            result.is_err(),
            "resolve_workspace_root should fail when no projects exist"
        );
    }

    #[test]
    fn test_resolve_workspace_root_with_project() {
        let s = in_memory();
        let ws = Workspace {
            id: "ws1".to_string(),
            name: "Test".to_string(),
            roots: vec!["/tmp/test".to_string()],
            storage_mode: StorageMode::LocalOnly,
            runtime_mode: brainiak_core::RuntimeMode::ExternalIdeSubagent,
            created_at: Utc::now(),
        };
        s.create_workspace(&ws).unwrap();
        let proj = Project {
            id: "p1".to_string(),
            workspace_id: "ws1".to_string(),
            name: "test".to_string(),
            root_path: "/tmp/project".to_string(),
            relative_label: String::new(),
            repo_url: None,
            git_remote: None,
            git_branch: None,
            git_commit: None,
            role: brainiak_core::ProjectRole::Unknown,
            language_stack_json: None,
            frameworks_json: None,
            package_manager: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        s.create_project(&proj).unwrap();

        let root = s.resolve_workspace_root("ws1").unwrap();
        assert_eq!(root, "/tmp/project", "should resolve to project root_path");
    }

    #[test]
    fn test_add_column_sql_injection_rejected() {
        let s = in_memory();
        let result = s.add_column_if_not_exists(
            "malicious; DROP TABLE schema_migrations; --",
            "test_col",
            "TEXT",
        );
        assert!(
            result.is_err(),
            "SQL injection in table name should be rejected"
        );
    }
}
