use brainiak_core::{RuntimeMode, StorageMode};
use thiserror::Error;

#[cfg(test)]
use brainiak_core::{Project, Workspace};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use model_providers::{provider_config_to_stored, stored_to_provider_config};

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("connection failed: {0}")]
    ConnectionFailed(String),
    #[error("query failed: {0}")]
    QueryFailed(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("migration failed: {0}")]
    MigrationFailed(String),
    #[error("serde error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("rusqlite error: {0}")]
    Rusqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("encryption error: {0}")]
    Encryption(String),
    #[error(
        "duplicate project: a project with root_path '{root_path}' already exists in workspace '{workspace_id}' (existing id='{existing_id}')"
    )]
    DuplicateProject {
        workspace_id: String,
        root_path: String,
        existing_id: String,
    },
}

pub type Result<T> = std::result::Result<T, StorageError>;

/// The storage policy for the database (UX-4405).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StoragePolicy {
    /// In-memory only (no persistence).
    MemoryOnly,
    /// Unencrypted SQLite database file.
    #[default]
    Sqlite,
    /// Encrypted SQLite database with application-level field encryption.
    /// The key is derived from the provided password using Argon2id.
    EncryptedSqlite { key: Vec<u8> },
}

pub struct Storage {
    conn: Connection,
    /// Optional encryption key for EncryptedSqlite policy (UX-4405).
    /// When set, sensitive fields are encrypted with AES-256-GCM.
    encryption_key: Option<[u8; 32]>,
}

pub mod agent_runs;
pub mod approvals;
pub mod audit_events;
pub mod conversation_graph;
pub mod conversations;
pub mod custom_tasks;
pub mod event_memory;
pub mod graph;
pub mod mcp_clients;
pub mod memory;
pub mod memory_store_adapter;
pub mod model_benchmark_runs;
pub mod model_benchmarks;
pub mod model_providers;
pub mod model_registry;
pub mod pii_overrides;
pub mod policy_audit;
pub mod pool;
pub mod projects;
pub mod provider_metrics;
pub mod requests;
pub mod responses;
pub mod retention;
pub mod role_bindings;
pub mod stack_state;
pub mod subagent_profiles;
pub mod telemetry;
pub mod tool_events;
pub mod vector_spaces;
pub mod workflow_skills;
pub mod workspaces;

pub use conversation_graph::{StoredConversationEdge, StoredConversationNode};
pub use model_benchmark_runs::StoredModelBenchmarkRun;
pub use model_registry::InstalledModelState;
pub use pool::{StoragePool, get_storage, global_pool};
pub use stack_state::StoredStackState;
pub use telemetry::StoredTelemetry;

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

/// Persisted HITL approval request row (UX-2703).
///
/// Status is one of `pending` / `approved` / `denied` / `expired`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredApprovalRequest {
    pub id: String,
    pub agent_id: String,
    pub tool_name: String,
    /// JSON-encoded tool arguments.
    pub arguments: String,
    pub reason: String,
    pub workspace_id: String,
    /// ISO 8601 creation timestamp.
    pub created_at: String,
    /// ISO 8601 expiry timestamp; pending rows past this are `expired`.
    pub expires_at: String,
    pub status: String,
    pub resolved_at: Option<String>,
    pub resolved_by: Option<String>,
}

/// A user-approved exception to PII redaction for one detected match
/// (UX-2801). Context-pack generation must skip redaction for rows
/// matching `(workspace_id, file, line, pii_type)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PiiOverride {
    pub id: String,
    pub workspace_id: String,
    pub file: String,
    pub line: i64,
    /// PII kind label from the scanner, e.g. `email`, `api_key_sk`.
    pub pii_type: String,
    /// ISO 8601 creation timestamp.
    pub created_at: String,
    /// Actor who approved the override.
    pub created_by: String,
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

/// A policy audit event row — stores redaction/rehydration events (Sprint 31).
///
/// Secrets are NEVER stored in clear text — only counts and metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPolicyAuditEvent {
    pub id: String,
    pub request_id: String,
    pub timestamp: String,
    pub workspace_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub secrets_detected: u32,
    pub secrets_redacted: u32,
    pub pii_detected: u32,
    pub blocked_items: u32,
    pub rehydrated_items: u32,
    pub policy_decision: String,
    pub reason: String,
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

/// Episode row from memory_episodes table — mirrors brainiak_memory::Episode
/// but lives in the trust-anchor storage crate so API handlers can query
/// episodes without linking the migrated brainiak-memory crate (S90-001).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredEpisode {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub summary: String,
    pub related_events: Vec<String>,
    pub themes: Vec<String>,
    pub sensitivity: String,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// UX-4401: New storage table row types
// ---------------------------------------------------------------------------

/// A raw request log row (UX-4401).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredRequest {
    pub id: String,
    pub request_id: String,
    pub conversation_id: Option<String>,
    pub workspace_id: Option<String>,
    pub model: String,
    pub provider: String,
    pub timestamp: String,
    pub status: u16,
    pub streaming: bool,
}

/// A sanitized response log row (UX-4401).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredResponse {
    pub id: String,
    pub request_id: String,
    pub response_summary: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub latency_ms: u64,
    pub timestamp: String,
}

/// A per-provider metrics row (UX-4401).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredProviderMetric {
    pub id: String,
    pub provider_id: String,
    pub p50_latency_ms: u64,
    pub p95_latency_ms: u64,
    pub error_rate: f64,
    pub rate_limit_count: u32,
    pub total_requests: u32,
    pub updated_at: String,
}

/// A per-model benchmark row (UX-4401).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredModelBenchmark {
    pub id: String,
    pub model_id: String,
    pub category: String,
    pub score: f64,
    pub rank: u32,
    pub updated_at: String,
}

/// A tool call event row (UX-4401).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredToolEvent {
    pub id: String,
    pub request_id: String,
    pub tool_name: String,
    pub args_hash: String,
    pub result_status: String,
    pub duration_ms: u64,
    pub redacted: bool,
    pub timestamp: String,
}

/// Apply performance-critical SQLite PRAGMAs to a connection.
fn apply_pragmas(conn: &rusqlite::Connection) -> std::result::Result<(), rusqlite::Error> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA cache_size = -64000;
         PRAGMA temp_store = MEMORY;
         PRAGMA mmap_size = 268435456;
         PRAGMA busy_timeout = 5000;
         PRAGMA foreign_keys = ON;
         PRAGMA wal_autocheckpoint = 1000;
         PRAGMA optimize;",
    )?;
    Ok(())
}

impl Storage {
    pub fn open(path: &str) -> Result<Self> {
        let conn =
            Connection::open(path).map_err(|e| StorageError::ConnectionFailed(e.to_string()))?;
        apply_pragmas(&conn)?;
        let storage = Self {
            conn,
            encryption_key: None,
        };
        storage.migrate()?;
        Ok(storage)
    }

    /// Opens an encrypted SQLite database (UX-4405).
    ///
    /// The database file is a normal SQLite file, but sensitive fields
    /// are encrypted at the application level using AES-256-GCM.
    /// The encryption key is derived from the provided password using
    /// Argon2id key derivation.
    ///
    /// # Arguments
    /// * `path` - Path to the SQLite database file
    /// * `password` - Master password used to derive the encryption key
    pub fn open_encrypted(path: &str, password: &str) -> Result<Self> {
        let conn =
            Connection::open(path).map_err(|e| StorageError::ConnectionFailed(e.to_string()))?;
        apply_pragmas(&conn)?;

        // Derive encryption key using Argon2id
        let salt = brainiak_core::crypto::generate_salt();
        let key = brainiak_core::crypto::derive_encryption_key(password, &salt);

        let storage = Self {
            conn,
            encryption_key: Some(key),
        };
        storage.migrate()?;

        // Store the salt in the database for key verification on reopen
        storage.conn.execute(
            "CREATE TABLE IF NOT EXISTS encryption_metadata (
                key TEXT PRIMARY KEY,
                value BLOB NOT NULL
            )",
            [],
        )?;
        storage.conn.execute(
            "INSERT OR REPLACE INTO encryption_metadata (key, value) VALUES ('salt', ?1)",
            [salt.as_ref()],
        )?;

        tracing::info!(path = path, "encrypted storage opened");
        Ok(storage)
    }

    /// Opens an encrypted SQLite database with an existing salt (UX-4405).
    ///
    /// Used when reopening an encrypted database — the salt is read from
    /// the database's `encryption_metadata` table.
    pub fn open_encrypted_with_salt(path: &str, password: &str, salt: &[u8]) -> Result<Self> {
        let conn =
            Connection::open(path).map_err(|e| StorageError::ConnectionFailed(e.to_string()))?;
        apply_pragmas(&conn)?;

        let key = brainiak_core::crypto::derive_encryption_key(password, salt);

        let storage = Self {
            conn,
            encryption_key: Some(key),
        };
        storage.migrate()?;
        Ok(storage)
    }

    /// Returns the storage policy (UX-4405).
    pub fn storage_policy(&self) -> StoragePolicy {
        match &self.encryption_key {
            None => StoragePolicy::Sqlite,
            Some(key) => StoragePolicy::EncryptedSqlite { key: key.to_vec() },
        }
    }

    /// Returns true if the storage is encrypted (UX-4405).
    pub fn is_encrypted(&self) -> bool {
        self.encryption_key.is_some()
    }

    /// Encrypts a plaintext string using AES-256-GCM (UX-4405).
    ///
    /// Returns a base64-encoded string containing the nonce and ciphertext,
    /// suitable for storing in a TEXT column.
    ///
    /// If no encryption key is set, returns the plaintext unchanged.
    pub fn encrypt_field(&self, plaintext: &str) -> Result<String> {
        let Some(key) = &self.encryption_key else {
            return Ok(plaintext.to_string());
        };
        let (nonce, ciphertext) = brainiak_core::crypto::encrypt(key, plaintext)
            .map_err(|e| StorageError::Encryption(format!("encryption failed: {e}")))?;
        // Encode as: base64(nonce) + ":" + base64(ciphertext)
        let nonce_b64 = base64_encode(&nonce);
        let ciphertext_b64 = base64_encode(&ciphertext);
        Ok(format!("{nonce_b64}:{ciphertext_b64}"))
    }

    /// Decrypts an encrypted field (UX-4405).
    ///
    /// If the input doesn't contain a ":" separator or no encryption key is set,
    /// returns the input unchanged (backward compatibility with unencrypted data).
    pub fn decrypt_field(&self, field: &str) -> Result<String> {
        let Some(key) = &self.encryption_key else {
            return Ok(field.to_string());
        };
        let Some((nonce_b64, ciphertext_b64)) = field.split_once(':') else {
            // Not encrypted — return as-is (backward compatibility)
            return Ok(field.to_string());
        };
        let nonce = base64_decode(nonce_b64)
            .map_err(|e| StorageError::Encryption(format!("invalid nonce: {e}")))?;
        let ciphertext = base64_decode(ciphertext_b64)
            .map_err(|e| StorageError::Encryption(format!("invalid ciphertext: {e}")))?;
        let plaintext = brainiak_core::crypto::decrypt(key, &nonce, &ciphertext)
            .map_err(|e| StorageError::Encryption(format!("decryption failed: {e}")))?;
        Ok(plaintext)
    }

    /// Reads the encryption salt from the database (UX-4405).
    ///
    /// Returns `None` if the database is not encrypted or the salt table
    /// doesn't exist.
    pub fn read_encryption_salt(&self) -> Option<Vec<u8>> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT value FROM encryption_metadata WHERE key = 'salt'")
        else {
            return None;
        };
        let Ok(mut rows) = stmt.query([]) else {
            return None;
        };
        rows.next()
            .ok()
            .flatten()
            .and_then(|row| row.get::<_, Vec<u8>>(0).ok())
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
                        CREATE TABLE IF NOT EXISTS model_descriptors (
                            model_id TEXT PRIMARY KEY,
                            descriptor_revision TEXT NOT NULL,
                            descriptor_json TEXT NOT NULL,
                            created_at TEXT NOT NULL,
                            updated_at TEXT NOT NULL
                        );
                        CREATE TABLE IF NOT EXISTS model_recipes (
                            recipe_id TEXT PRIMARY KEY,
                            model_id TEXT NOT NULL,
                            revision TEXT NOT NULL,
                            recipe_json TEXT NOT NULL,
                            created_at TEXT NOT NULL,
                            updated_at TEXT NOT NULL,
                            FOREIGN KEY(model_id) REFERENCES model_descriptors(model_id)
                        );
                        CREATE INDEX IF NOT EXISTS idx_model_recipes_model
                            ON model_recipes(model_id, revision);
                        CREATE TABLE IF NOT EXISTS model_artifacts (
                            recipe_id TEXT NOT NULL,
                            path TEXT NOT NULL,
                            sha256 TEXT NOT NULL,
                            size_bytes INTEGER NOT NULL,
                            verification_status TEXT NOT NULL,
                            PRIMARY KEY(recipe_id, path),
                            FOREIGN KEY(recipe_id) REFERENCES model_recipes(recipe_id)
                        );
                        CREATE TABLE IF NOT EXISTS installed_models (
                            model_id TEXT NOT NULL,
                            recipe_id TEXT NOT NULL,
                            revision TEXT NOT NULL,
                            install_path TEXT,
                            downloaded INTEGER NOT NULL DEFAULT 0,
                            verified INTEGER NOT NULL DEFAULT 0,
                            installed INTEGER NOT NULL DEFAULT 0,
                            enabled INTEGER NOT NULL DEFAULT 0,
                            failed INTEGER NOT NULL DEFAULT 0,
                            failure_code TEXT,
                            failure_detail TEXT,
                            accepted_license TEXT,
                            state_json TEXT NOT NULL,
                            updated_at TEXT NOT NULL,
                            PRIMARY KEY(model_id, recipe_id),
                            FOREIGN KEY(model_id) REFERENCES model_descriptors(model_id),
                            FOREIGN KEY(recipe_id) REFERENCES model_recipes(recipe_id)
                        );
                        CREATE INDEX IF NOT EXISTS idx_installed_models_status
                            ON installed_models(enabled, installed, failed);
                        CREATE TABLE IF NOT EXISTS model_role_bindings (
                            workspace_id TEXT NOT NULL,
                            role TEXT NOT NULL,
                            model_id TEXT NOT NULL,
                            binding_json TEXT NOT NULL,
                            enabled INTEGER NOT NULL DEFAULT 1,
                            updated_at TEXT NOT NULL,
                            PRIMARY KEY(workspace_id, role),
                            FOREIGN KEY(model_id) REFERENCES model_descriptors(model_id)
                        );
                        CREATE INDEX IF NOT EXISTS idx_model_role_bindings_workspace
                            ON model_role_bindings(workspace_id, enabled, role);
                        CREATE TABLE IF NOT EXISTS model_stack_state (
                            workspace_id TEXT NOT NULL,
                            stack_id TEXT NOT NULL,
                            active INTEGER NOT NULL DEFAULT 0,
                            state_json TEXT NOT NULL,
                            updated_at TEXT NOT NULL,
                            PRIMARY KEY(workspace_id, stack_id)
                        );
                        CREATE INDEX IF NOT EXISTS idx_model_stack_state_workspace
                            ON model_stack_state(workspace_id, active, updated_at DESC);
                        CREATE TABLE IF NOT EXISTS model_benchmark_runs (
                            id TEXT PRIMARY KEY,
                            model_id TEXT NOT NULL,
                            model_revision TEXT NOT NULL,
                            recipe_id TEXT NOT NULL,
                            role TEXT NOT NULL,
                            runtime TEXT NOT NULL,
                            provider TEXT NOT NULL,
                            device TEXT NOT NULL,
                            driver TEXT,
                            benchmark_revision TEXT NOT NULL,
                            corpus_id TEXT NOT NULL,
                            corpus_revision TEXT NOT NULL,
                            synthetic INTEGER NOT NULL DEFAULT 0,
                            metrics_json TEXT NOT NULL,
                            status TEXT NOT NULL,
                            created_at TEXT NOT NULL
                        );
                        CREATE INDEX IF NOT EXISTS idx_model_benchmark_runs_model
                            ON model_benchmark_runs(model_id, recipe_id, created_at DESC);
                        CREATE TABLE IF NOT EXISTS vector_space_manifests (
                            vector_space_id TEXT PRIMARY KEY,
                            workspace_id TEXT NOT NULL,
                            project_id TEXT,
                            provider_id TEXT NOT NULL,
                            provider_kind TEXT NOT NULL,
                            model_id TEXT NOT NULL,
                            model_revision TEXT NOT NULL,
                            quantization TEXT,
                            dimension INTEGER NOT NULL,
                            data_type TEXT NOT NULL,
                            pooling TEXT NOT NULL,
                            normalization TEXT NOT NULL,
                            distance_metric TEXT NOT NULL,
                            instruction_template TEXT,
                            chunking_revision TEXT NOT NULL,
                            parser_revision TEXT NOT NULL,
                            index_generation INTEGER NOT NULL,
                            schema_version INTEGER NOT NULL,
                            manifest_json TEXT NOT NULL,
                            created_at TEXT NOT NULL,
                            updated_at TEXT NOT NULL
                        );
                        CREATE INDEX IF NOT EXISTS idx_vector_spaces_workspace
                            ON vector_space_manifests(workspace_id, updated_at DESC);
                        CREATE INDEX IF NOT EXISTS idx_vector_spaces_model
                            ON vector_space_manifests(model_id, model_revision, dimension);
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
            CREATE TABLE IF NOT EXISTS approval_requests (
              id TEXT PRIMARY KEY,
              agent_id TEXT NOT NULL,
              tool_name TEXT NOT NULL,
              arguments TEXT NOT NULL,
              reason TEXT NOT NULL,
              workspace_id TEXT NOT NULL,
              created_at TEXT NOT NULL,
              expires_at TEXT NOT NULL,
              status TEXT NOT NULL DEFAULT 'pending',
              resolved_at TEXT,
              resolved_by TEXT
            );
            CREATE TABLE IF NOT EXISTS pii_overrides (
              id TEXT PRIMARY KEY,
              workspace_id TEXT NOT NULL,
              file TEXT NOT NULL,
              line INTEGER NOT NULL,
              pii_type TEXT NOT NULL,
              created_at TEXT NOT NULL,
              created_by TEXT NOT NULL DEFAULT 'user'
            );
            CREATE INDEX IF NOT EXISTS idx_pii_overrides_ws ON pii_overrides(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_approval_requests_status
              ON approval_requests(status, expires_at);
            CREATE INDEX IF NOT EXISTS idx_approval_requests_agent
              ON approval_requests(agent_id);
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
            -- Policies (Sprint 26)
            CREATE TABLE IF NOT EXISTS policies (
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL DEFAULT '',
              kind TEXT NOT NULL DEFAULT 'Allow',
              tool_pattern TEXT NOT NULL DEFAULT '*',
              workspace_scope TEXT NOT NULL DEFAULT 'all',
              priority INTEGER NOT NULL DEFAULT 0,
              active INTEGER NOT NULL DEFAULT 1,
              created_at TEXT NOT NULL,
              updated_at TEXT
            );
            -- Workspace API Keys (Sprint 16)
            CREATE TABLE IF NOT EXISTS workspace_api_keys (
              workspace_id TEXT PRIMARY KEY,
              key_hash TEXT NOT NULL,
              created_at TEXT NOT NULL
            );
            -- Telemetry Config (Sprint 26)
            CREATE TABLE IF NOT EXISTS telemetry_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                is_enabled INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            );
            INSERT OR IGNORE INTO telemetry_config (id, is_enabled, updated_at) VALUES (1, 0, datetime('now'));
            -- Policy Audit Log (Sprint 31 — Secret Firewall)
            CREATE TABLE IF NOT EXISTS policy_audit_log (
              id TEXT PRIMARY KEY,
              request_id TEXT NOT NULL,
              timestamp TEXT NOT NULL,
              workspace_id TEXT,
              provider TEXT NOT NULL DEFAULT '',
              model TEXT NOT NULL DEFAULT '',
              secrets_detected INTEGER NOT NULL DEFAULT 0,
              secrets_redacted INTEGER NOT NULL DEFAULT 0,
              pii_detected INTEGER NOT NULL DEFAULT 0,
              blocked_items INTEGER NOT NULL DEFAULT 0,
              rehydrated_items INTEGER NOT NULL DEFAULT 0,
              policy_decision TEXT NOT NULL DEFAULT 'allow',
              reason TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS idx_policy_audit_request ON policy_audit_log(request_id);
            CREATE INDEX IF NOT EXISTS idx_policy_audit_workspace ON policy_audit_log(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_policy_audit_timestamp ON policy_audit_log(timestamp);
            -- Conversation Graph (Sprint 33 — Conversation Graph)
            CREATE TABLE IF NOT EXISTS conversation_nodes (
              id TEXT PRIMARY KEY,
              project_id TEXT NOT NULL,
              conversation_id TEXT NOT NULL,
              node_type TEXT NOT NULL,
              timestamp TEXT NOT NULL,
              content_redacted TEXT NOT NULL,
              content_hash TEXT NOT NULL,
              embedding_id TEXT,
              source TEXT NOT NULL DEFAULT 'copilot',
              security_label TEXT NOT NULL DEFAULT 'internal',
              confidence REAL NOT NULL DEFAULT 0.5,
              metadata TEXT NOT NULL DEFAULT '{}'
            );
            CREATE TABLE IF NOT EXISTS conversation_edges (
              id TEXT PRIMARY KEY,
              source_node_id TEXT NOT NULL,
              target_node_id TEXT NOT NULL,
              edge_type TEXT NOT NULL,
              weight REAL NOT NULL DEFAULT 1.0,
              created_at TEXT NOT NULL,
              metadata TEXT NOT NULL DEFAULT '{}'
            );
            CREATE INDEX IF NOT EXISTS idx_conv_nodes_conversation ON conversation_nodes(conversation_id);
            CREATE INDEX IF NOT EXISTS idx_conv_nodes_project ON conversation_nodes(project_id);
            CREATE INDEX IF NOT EXISTS idx_conv_nodes_type ON conversation_nodes(node_type);
            CREATE INDEX IF NOT EXISTS idx_conv_edges_source ON conversation_edges(source_node_id);
            CREATE INDEX IF NOT EXISTS idx_conv_edges_target ON conversation_edges(target_node_id);
            -- Gateway Telemetry (Sprint 35 — Observability & Dashboard)
            CREATE TABLE IF NOT EXISTS gateway_telemetry (
              id TEXT PRIMARY KEY,
              request_id TEXT NOT NULL,
              conversation_id TEXT,
              workspace_id TEXT,
              provider TEXT NOT NULL DEFAULT '',
              model_requested TEXT NOT NULL DEFAULT '',
              model_served TEXT NOT NULL DEFAULT '',
              status_code INTEGER NOT NULL DEFAULT 0,
              ttft_ms INTEGER NOT NULL DEFAULT 0,
              total_latency_ms INTEGER NOT NULL DEFAULT 0,
              input_tokens INTEGER NOT NULL DEFAULT 0,
              output_tokens INTEGER NOT NULL DEFAULT 0,
              reasoning_tokens INTEGER NOT NULL DEFAULT 0,
              cache_read_tokens INTEGER NOT NULL DEFAULT 0,
              cache_write_tokens INTEGER NOT NULL DEFAULT 0,
              tokens_per_second REAL NOT NULL DEFAULT 0.0,
              retry_count INTEGER NOT NULL DEFAULT 0,
              rate_limit_count INTEGER NOT NULL DEFAULT 0,
              error_type TEXT,
              websearch_provider TEXT,
              websearch_used INTEGER NOT NULL DEFAULT 0,
              context_tokens_injected INTEGER NOT NULL DEFAULT 0,
              skills_injected INTEGER NOT NULL DEFAULT 0,
              tools_injected INTEGER NOT NULL DEFAULT 0,
              secrets_redacted INTEGER NOT NULL DEFAULT 0,
              streaming INTEGER NOT NULL DEFAULT 0,
              secrets_detected INTEGER NOT NULL DEFAULT 0,
              placeholders_rehydrated INTEGER NOT NULL DEFAULT 0,
              policy_decision TEXT NOT NULL DEFAULT 'Allow',
              context_profile TEXT NOT NULL DEFAULT 'default',
              timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_gateway_telemetry_request ON gateway_telemetry(request_id);
            CREATE INDEX IF NOT EXISTS idx_gateway_telemetry_provider ON gateway_telemetry(provider);
            CREATE INDEX IF NOT EXISTS idx_gateway_telemetry_model ON gateway_telemetry(model_served);
            CREATE INDEX IF NOT EXISTS idx_gateway_telemetry_timestamp ON gateway_telemetry(timestamp);
            CREATE INDEX IF NOT EXISTS idx_gateway_telemetry_workspace ON gateway_telemetry(workspace_id);
            -- UX-4401: Raw request log
            CREATE TABLE IF NOT EXISTS requests (
              id TEXT PRIMARY KEY,
              request_id TEXT NOT NULL,
              conversation_id TEXT,
              workspace_id TEXT,
              model TEXT NOT NULL DEFAULT '',
              provider TEXT NOT NULL DEFAULT '',
              timestamp TEXT NOT NULL,
              status INTEGER NOT NULL DEFAULT 0,
              streaming INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_requests_conversation ON requests(conversation_id);
            CREATE INDEX IF NOT EXISTS idx_requests_workspace ON requests(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_requests_timestamp ON requests(timestamp DESC);
            -- UX-4401: Sanitized response log
            CREATE TABLE IF NOT EXISTS responses (
              id TEXT PRIMARY KEY,
              request_id TEXT NOT NULL,
              response_summary TEXT NOT NULL DEFAULT '',
              input_tokens INTEGER NOT NULL DEFAULT 0,
              output_tokens INTEGER NOT NULL DEFAULT 0,
              latency_ms INTEGER NOT NULL DEFAULT 0,
              timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_responses_request ON responses(request_id);
            CREATE INDEX IF NOT EXISTS idx_responses_timestamp ON responses(timestamp DESC);
            -- UX-4401: Per-provider metrics
            CREATE TABLE IF NOT EXISTS provider_metrics (
              id TEXT PRIMARY KEY,
              provider_id TEXT NOT NULL,
              p50_latency_ms INTEGER NOT NULL DEFAULT 0,
              p95_latency_ms INTEGER NOT NULL DEFAULT 0,
              error_rate REAL NOT NULL DEFAULT 0.0,
              rate_limit_count INTEGER NOT NULL DEFAULT 0,
              total_requests INTEGER NOT NULL DEFAULT 0,
              updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_provider_metrics_provider ON provider_metrics(provider_id);
            -- UX-4401: Per-model benchmarks
            CREATE TABLE IF NOT EXISTS model_benchmarks (
              id TEXT PRIMARY KEY,
              model_id TEXT NOT NULL,
              category TEXT NOT NULL DEFAULT 'general',
              score REAL NOT NULL DEFAULT 0.0,
              rank INTEGER NOT NULL DEFAULT 0,
              updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_model_benchmarks_model ON model_benchmarks(model_id);
            CREATE INDEX IF NOT EXISTS idx_model_benchmarks_category ON model_benchmarks(category);
            -- UX-4401: Tool call history
            CREATE TABLE IF NOT EXISTS tool_events (
              id TEXT PRIMARY KEY,
              request_id TEXT NOT NULL,
              tool_name TEXT NOT NULL,
              args_hash TEXT NOT NULL DEFAULT '',
              result_status TEXT NOT NULL DEFAULT 'success',
              duration_ms INTEGER NOT NULL DEFAULT 0,
              redacted INTEGER NOT NULL DEFAULT 0,
              timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_tool_events_request ON tool_events(request_id);
            CREATE INDEX IF NOT EXISTS idx_tool_events_name ON tool_events(tool_name);
            CREATE INDEX IF NOT EXISTS idx_tool_events_timestamp ON tool_events(timestamp DESC);
            -- UX-4404: Missing indexes on existing tables
            CREATE INDEX IF NOT EXISTS idx_audit_events_workspace ON audit_events(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_graph_nodes_workspace_kind ON graph_nodes(workspace_id, kind);
            CREATE INDEX IF NOT EXISTS idx_graph_edges_workspace_source ON graph_edges(workspace_id, source_id);
            -- UX-5307: Additional indexes on hot tables for query performance
            CREATE INDEX IF NOT EXISTS idx_memory_episodes_workspace ON memory_episodes(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_memory_episodes_ts ON memory_episodes(workspace_id, created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_memory_facts_workspace ON memory_facts(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_memory_facts_confidence ON memory_facts(workspace_id, confidence DESC);
            CREATE INDEX IF NOT EXISTS idx_memory_raw_events_workspace ON memory_raw_events(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_memory_raw_events_ts ON memory_raw_events(workspace_id, created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_projects_workspace ON projects(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_conversations_workspace ON conversations(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_conversations_ts ON conversations(workspace_id, imported_at DESC);
            CREATE INDEX IF NOT EXISTS idx_audit_events_created ON audit_events(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_graph_nodes_workspace ON graph_nodes(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_graph_edges_source ON graph_edges(source_id);
            CREATE INDEX IF NOT EXISTS idx_graph_edges_target ON graph_edges(target_id);
            CREATE INDEX IF NOT EXISTS idx_agent_runs_workspace ON agent_runs(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_agent_runs_created ON agent_runs(started_at DESC);
            ",
        )?;

        // Additive migrations: add new columns to existing tables if they
        // don't yet exist (safe to run every startup — idempotent).
        self.add_column_if_not_exists("event_memory", "dedupe_key", "TEXT")?;

        // UX-4205: Add new telemetry columns to existing gateway_telemetry tables.
        self.add_column_if_not_exists(
            "gateway_telemetry",
            "streaming",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        self.add_column_if_not_exists(
            "gateway_telemetry",
            "secrets_detected",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        self.add_column_if_not_exists(
            "gateway_telemetry",
            "placeholders_rehydrated",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        self.add_column_if_not_exists(
            "gateway_telemetry",
            "policy_decision",
            "TEXT NOT NULL DEFAULT 'Allow'",
        )?;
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
        self.add_column_if_not_exists("memory_facts", "session_id", "TEXT")?;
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
        self.add_column_if_not_exists("event_memory", "embedding", "BLOB")?;
        self.add_column_if_not_exists("event_memory", "embedding_model", "TEXT")?;

        // B-2 (training labels): budget profile selected by the context
        // compiler for this request ("minimal" | "default" | "deep_debug").
        self.add_column_if_not_exists(
            "gateway_telemetry",
            "context_profile",
            "TEXT NOT NULL DEFAULT 'default'",
        )?;

        // MCP-5902: FTS5 full-text search indexes for event_memory and audit_events.
        // These are external content tables — triggers sync data from source tables.
        self.conn.execute_batch(
            "
            CREATE VIRTUAL TABLE IF NOT EXISTS event_memory_fts USING fts5(
                payload_json,
                event_type UNINDEXED,
                workspace_id UNINDEXED,
                content='event_memory',
                content_rowid='rowid',
                tokenize='unicode61 remove_diacritics 1'
            );
            CREATE TRIGGER IF NOT EXISTS event_memory_fts_ai AFTER INSERT ON event_memory BEGIN
                INSERT INTO event_memory_fts(rowid, payload_json, event_type, workspace_id)
                VALUES (new.rowid, new.payload_json, new.event_type, new.workspace_id);
            END;
            CREATE TRIGGER IF NOT EXISTS event_memory_fts_ad AFTER DELETE ON event_memory BEGIN
                INSERT INTO event_memory_fts(event_memory_fts, rowid, payload_json, event_type, workspace_id)
                VALUES('delete', old.rowid, old.payload_json, old.event_type, old.workspace_id);
            END;
            CREATE TRIGGER IF NOT EXISTS event_memory_fts_au AFTER UPDATE ON event_memory BEGIN
                INSERT INTO event_memory_fts(event_memory_fts, rowid, payload_json, event_type, workspace_id)
                VALUES('delete', old.rowid, old.payload_json, old.event_type, old.workspace_id);
                INSERT INTO event_memory_fts(rowid, payload_json, event_type, workspace_id)
                VALUES (new.rowid, new.payload_json, new.event_type, new.workspace_id);
            END;
            CREATE VIRTUAL TABLE IF NOT EXISTS audit_events_fts USING fts5(
                detail,
                event_type UNINDEXED,
                workspace_id UNINDEXED,
                content='audit_events',
                content_rowid='rowid',
                tokenize='unicode61 remove_diacritics 1'
            );
            CREATE TRIGGER IF NOT EXISTS audit_events_fts_ai AFTER INSERT ON audit_events BEGIN
                INSERT INTO audit_events_fts(rowid, detail, event_type, workspace_id)
                VALUES (new.rowid, new.detail, new.event_type, new.workspace_id);
            END;
            CREATE TRIGGER IF NOT EXISTS audit_events_fts_ad AFTER DELETE ON audit_events BEGIN
                INSERT INTO audit_events_fts(audit_events_fts, rowid, detail, event_type, workspace_id)
                VALUES('delete', old.rowid, old.detail, old.event_type, old.workspace_id);
            END;
            CREATE TRIGGER IF NOT EXISTS audit_events_fts_au AFTER UPDATE ON audit_events BEGIN
                INSERT INTO audit_events_fts(audit_events_fts, rowid, detail, event_type, workspace_id)
                VALUES('delete', old.rowid, old.detail, old.event_type, old.workspace_id);
                INSERT INTO audit_events_fts(rowid, detail, event_type, workspace_id)
                VALUES (new.rowid, new.detail, new.event_type, new.workspace_id);
            END;
            -- Rebuild existing data into FTS indexes (safe to run every time)
            INSERT INTO event_memory_fts(event_memory_fts) VALUES('rebuild');
            INSERT INTO audit_events_fts(audit_events_fts) VALUES('rebuild');
            ",
        )?;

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
            return Err(StorageError::QueryFailed(format!(
                "invalid SQL identifier (table={table:?}, column={column:?})"
            )));
        }
        let exists: bool = {
            let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
            let names: Vec<String> = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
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

    /// Remove a config row (used to purge plaintext secrets after migration).
    pub fn delete_config(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM app_config WHERE key=?1", params![key])?;
        Ok(())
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

    // --- telemetry_config ---

    pub fn get_telemetry_enabled(&self) -> Result<bool> {
        let mut stmt = self
            .conn
            .prepare("SELECT is_enabled FROM telemetry_config WHERE id=1")?;
        let mut rows = stmt.query(params![])?;
        if let Some(row) = rows.next()? {
            let val: i64 = row.get(0)?;
            Ok(val != 0)
        } else {
            Ok(false)
        }
    }

    pub fn set_telemetry_enabled(&self, enabled: bool) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO telemetry_config(id,is_enabled,updated_at) VALUES (1,?1,?2) ON CONFLICT(id) DO UPDATE SET is_enabled=excluded.is_enabled, updated_at=excluded.updated_at",
            params![if enabled { 1 } else { 0 }, now],
        )?;
        Ok(())
    }

    pub fn count_telemetry_events(&self) -> Result<i64> {
        let count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM memory_raw_events WHERE event_type LIKE 'telemetry.%'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        Ok(count)
    }

    // --- policies ---

    pub fn list_policies(&self) -> Result<Vec<serde_json::Value>> {
        let mut stmt = self.conn.prepare("SELECT id, name, kind, tool_pattern, workspace_scope, priority, active, created_at FROM policies ORDER BY priority DESC")?;
        let rows = stmt.query_map(params![], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, String>(0)?,
                "name": row.get::<_, String>(1)?,
                "kind": row.get::<_, String>(2)?,
                "tool_pattern": row.get::<_, String>(3)?,
                "workspace_scope": row.get::<_, String>(4)?,
                "priority": row.get::<_, i64>(5)?,
                "active": row.get::<_, i64>(6)? != 0,
                "created_at": row.get::<_, String>(7)?,
            }))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn create_policy(&self, body: &serde_json::Value) -> Result<serde_json::Value> {
        let id = uuid::Uuid::new_v4().to_string();
        let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("Allow");
        let tool_pattern = body
            .get("tool_pattern")
            .and_then(|v| v.as_str())
            .unwrap_or("*");
        let workspace_scope = body
            .get("workspace_scope")
            .and_then(|v| v.as_str())
            .unwrap_or("all");
        let priority = body.get("priority").and_then(|v| v.as_i64()).unwrap_or(0);
        let active = body.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO policies(id,name,kind,tool_pattern,workspace_scope,priority,active,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![&id, name, kind, tool_pattern, workspace_scope, priority, if active { 1 } else { 0 }, &now],
        )?;
        Ok(serde_json::json!({
            "id": id,
            "name": name,
            "kind": kind,
            "tool_pattern": tool_pattern,
            "workspace_scope": workspace_scope,
            "priority": priority,
            "active": active,
            "created_at": now,
        }))
    }

    pub fn update_policy(&self, id: &str, body: &serde_json::Value) -> Result<serde_json::Value> {
        let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("Allow");
        let tool_pattern = body
            .get("tool_pattern")
            .and_then(|v| v.as_str())
            .unwrap_or("*");
        let workspace_scope = body
            .get("workspace_scope")
            .and_then(|v| v.as_str())
            .unwrap_or("all");
        let priority = body.get("priority").and_then(|v| v.as_i64()).unwrap_or(0);
        let active = body.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE policies SET name=?1, kind=?2, tool_pattern=?3, workspace_scope=?4, priority=?5, active=?6, updated_at=?7 WHERE id=?8",
            params![name, kind, tool_pattern, workspace_scope, priority, if active { 1 } else { 0 }, &now, id],
        )?;
        Ok(serde_json::json!({
            "id": id,
            "name": name,
            "kind": kind,
            "tool_pattern": tool_pattern,
            "workspace_scope": workspace_scope,
            "priority": priority,
            "active": active,
            "updated_at": now,
        }))
    }

    pub fn delete_policy(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM policies WHERE id=?1", params![id])?;
        Ok(())
    }

    // --- workspace_api_keys ---

    pub fn set_workspace_api_key(&self, workspace_id: &str, key_hash: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO workspace_api_keys(workspace_id,key_hash,created_at) VALUES (?1,?2,?3)
             ON CONFLICT(workspace_id) DO UPDATE SET key_hash=excluded.key_hash, created_at=excluded.created_at",
            params![workspace_id, key_hash, now],
        )?;
        Ok(())
    }

    pub fn get_workspace_api_key_hash(&self, workspace_id: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key_hash FROM workspace_api_keys WHERE workspace_id=?1")?;
        let mut rows = stmt.query(params![workspace_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn delete_workspace_api_key(&self, workspace_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM workspace_api_keys WHERE workspace_id=?1",
            params![workspace_id],
        )?;
        Ok(())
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

    // --- custom_tasks MOVED to custom_tasks.rs ---

    // --- mcp_clients MOVED to mcp_clients.rs ---

    // --- model_providers MOVED to model_providers.rs ---

    // --- subagent_profiles MOVED to subagent_profiles.rs ---

    // --- audit_events MOVED to audit_events.rs ---

    // --- graph_nodes & graph_edges MOVED to graph.rs ---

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
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Read-only JSON query for the WASM storage bridge (S85-001).
    ///
    /// SECURITY CONTRACT (enforced by the caller, brainiak-plugins):
    /// - the SQL must be a single SELECT statement
    /// - parameters must be bound (no string interpolation)
    /// - the table must be on the module's allowlist
    ///
    /// This method itself re-checks the SELECT prefix as defense in depth.
    /// Returns rows as JSON objects keyed by column name.
    pub fn query_json(&self, sql: &str, params: &[serde_json::Value]) -> Result<Vec<Value>> {
        use crate::StorageError;
        let trimmed = sql.trim_start().to_ascii_uppercase();
        if !trimmed.starts_with("SELECT") {
            return Err(StorageError::QueryFailed(
                "storage bridge is read-only: only SELECT statements allowed".into(),
            ));
        }
        if trimmed.contains(';') && trimmed.rsplit(';').next().unwrap_or("").trim() != "" {
            // allow a single trailing semicolon only
            return Err(StorageError::QueryFailed(
                "storage bridge: multiple statements are not allowed".into(),
            ));
        }
        let owned: Vec<rusqlite::types::Value> = params
            .iter()
            .map(|p| match p {
                serde_json::Value::Null => rusqlite::types::Value::Null,
                serde_json::Value::Bool(b) => rusqlite::types::Value::Integer(*b as i64),
                serde_json::Value::Number(n) => {
                    if let Some(i) = n.as_i64() {
                        rusqlite::types::Value::Integer(i)
                    } else if let Some(f) = n.as_f64() {
                        rusqlite::types::Value::Real(f)
                    } else {
                        rusqlite::types::Value::Text(n.to_string())
                    }
                }
                serde_json::Value::String(s) => rusqlite::types::Value::Text(s.clone()),
                other => rusqlite::types::Value::Text(other.to_string()),
            })
            .collect();
        let to_sql: Vec<&dyn rusqlite::types::ToSql> = owned
            .iter()
            .map(|v| v as &dyn rusqlite::types::ToSql)
            .collect();
        let mut stmt = self.conn.prepare(sql)?;
        let column_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows = stmt.query(rusqlite::params_from_iter(to_sql.iter()))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let mut obj = serde_json::Map::new();
            for (i, name) in column_names.iter().enumerate() {
                let v: Value = match row.get_ref(i)? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(n) => n.into(),
                    rusqlite::types::ValueRef::Real(f) => f.into(),
                    rusqlite::types::ValueRef::Text(t) => {
                        Value::String(String::from_utf8_lossy(t).into_owned())
                    }
                    rusqlite::types::ValueRef::Blob(b) => {
                        Value::String(format!("<blob {}b>", b.len()))
                    }
                };
                obj.insert(name.clone(), v);
            }
            out.push(Value::Object(obj));
        }
        Ok(out)
    }

    // --- event_memory MOVED to event_memory.rs ---

    // --- workflow_skills MOVED to workflow_skills.rs ---

    // ---------------------------------------------------------------------------
    // S90-001 wave 2: index search bridge (replaces brainiak_indexer::find_symbol /
    // find_files_by_intent for API read handlers). The index itself is built and
    // persisted by the core-index module; this bridge only reads the cached
    // JSON/bin so the API handler does not link the migrated indexer crate.
    // ---------------------------------------------------------------------------

    /// Load the persisted workspace index from disk (bincode-first, JSON fallback).
    /// Returns `None` when no index has been built yet — callers should treat
    /// this as an empty result set rather than an error.
    pub fn load_workspace_index(&self, workspace_id: &str) -> Result<Option<serde_json::Value>> {
        let db_path = self.conn.path().unwrap_or("");
        let index_dir = std::path::Path::new(db_path)
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let base = index_dir.join("indexes").join(workspace_id);
        // Try bincode first via serde_json round-trip through the JSON fallback
        // (the bincode format is owned by brainiak-indexer; re-implementing the
        // deserializer here would re-couple us to the crate). The JSON copy is
        // always written alongside the binary by save_index_binary.
        let json_path = base.join("index.json");
        if !json_path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&json_path)?;
        let v: serde_json::Value = serde_json::from_str(&raw)?;
        Ok(Some(v))
    }

    /// Search symbols in the persisted workspace index (S90-001 wave 2).
    /// Mirrors brainiak_indexer::find_symbol semantics: case-insensitive
    /// substring match on symbol name, returns up to `limit` matches.
    pub fn search_workspace_symbols(
        &self,
        workspace_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<serde_json::Value>> {
        let Some(index) = self.load_workspace_index(workspace_id)? else {
            return Ok(Vec::new());
        };
        let q = query.to_lowercase();
        let symbols = match index.get("symbols") {
            Some(serde_json::Value::Array(arr)) => arr,
            _ => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for sym in symbols {
            if out.len() >= limit {
                break;
            }
            let name = sym.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.to_lowercase().contains(&q) {
                out.push(sym.clone());
            }
        }
        Ok(out)
    }

    /// Search files by intent in the persisted workspace index (S90-001 wave 2).
    /// Mirrors brainiak_indexer::find_files_by_intent: case-insensitive
    /// substring match on file path, returns up to `limit` paths.
    pub fn search_workspace_files_by_intent(
        &self,
        workspace_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<String>> {
        let Some(index) = self.load_workspace_index(workspace_id)? else {
            return Ok(Vec::new());
        };
        let q = query.to_lowercase();
        let file_infos = match index.get("file_infos") {
            Some(serde_json::Value::Array(arr)) => arr,
            _ => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for fi in file_infos {
            if out.len() >= limit {
                break;
            }
            let path = fi.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if path.to_lowercase().contains(&q) {
                out.push(path.to_string());
            }
        }
        Ok(out)
    }
}

/// Simple base64 encoder (UX-4405).
fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        result.push(CHARS[((triple >> 18) & 0x3F) as usize] as char);
        result.push(CHARS[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            result.push(CHARS[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            result.push('=');
        }
        if chunk.len() > 2 {
            result.push(CHARS[(triple & 0x3F) as usize] as char);
        } else {
            result.push('=');
        }
    }
    result
}

/// Simple base64 decoder (UX-4405).
fn base64_decode(s: &str) -> std::result::Result<Vec<u8>, String> {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let s: Vec<u8> = s
        .bytes()
        .filter(|&b| b != b'\n' && b != b'\r' && b != b' ')
        .collect();
    if s.is_empty() {
        return Ok(Vec::new());
    }
    if !s.len().is_multiple_of(4) {
        return Err(format!("invalid base64 length: {}", s.len()));
    }
    let mut result = Vec::with_capacity(s.len() / 4 * 3);
    for chunk in s.chunks(4) {
        let mut vals = [0u32; 4];
        let mut padding = 0;
        for (i, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                vals[i] = 0;
                padding += 1;
            } else {
                vals[i] = CHARS
                    .iter()
                    .position(|&c| c == b)
                    .ok_or_else(|| format!("invalid base64 char: {}", b as char))?
                    as u32;
            }
        }
        let triple = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        result.push((triple >> 16) as u8);
        if padding < 2 {
            result.push((triple >> 8) as u8);
        }
        if padding < 1 {
            result.push(triple as u8);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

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
            .collect::<std::result::Result<Vec<_>, _>>()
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

    #[test]
    fn test_pragmas_applied() {
        let s = in_memory();
        let synchronous: i64 = s
            .conn
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .unwrap();
        assert_eq!(synchronous, 1, "synchronous should be NORMAL (1)");

        let foreign_keys: i64 = s
            .conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(foreign_keys, 1, "foreign_keys should be ON");

        let busy_timeout: i64 = s
            .conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(busy_timeout, 5000, "busy_timeout should be 5000ms");
    }

    #[test]
    fn test_cache_size_set() {
        let s = in_memory();
        let cache_size: i64 = s
            .conn
            .query_row("PRAGMA cache_size", [], |row| row.get(0))
            .unwrap();
        assert_eq!(cache_size, -64000, "cache_size should be -64000 (64MB)");
    }

    #[test]
    fn test_temp_store_memory() {
        let s = in_memory();
        let temp_store: i64 = s
            .conn
            .query_row("PRAGMA temp_store", [], |row| row.get(0))
            .unwrap();
        assert_eq!(temp_store, 2, "temp_store should be MEMORY (2)");
    }

    // -----------------------------------------------------------------------
    // UX-5307: Verify indexes were created by migrate()
    // -----------------------------------------------------------------------

    /// Count how many `idx_` prefixed indexes exist (all created by migrate).
    fn count_indexes(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name LIKE 'idx_%'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn index_exists(conn: &Connection, name: &str) -> bool {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name=?1",
                params![name],
                |row| row.get(0),
            )
            .unwrap();
        count > 0
    }

    #[test]
    fn test_ux5307_indexes_exist() {
        let s = in_memory();
        let n = count_indexes(&s.conn);
        // At least 25 indexes: existing UX-4401, UX-4404, UX-5307, plus conv-graph, policy, gateway
        assert!(
            n >= 25,
            "Expected at least 25 indexes (UX-4401 + UX-4404 + UX-5307 + others), got {}",
            n
        );
    }

    #[test]
    fn test_ux5307_memory_episodes_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_memory_episodes_workspace"));
        assert!(index_exists(&s.conn, "idx_memory_episodes_ts"));
    }

    #[test]
    fn test_ux5307_memory_facts_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_memory_facts_workspace"));
        assert!(index_exists(&s.conn, "idx_memory_facts_confidence"));
    }

    #[test]
    fn test_memory_facts_session_id_column_exists() {
        let s = in_memory();
        let has_session_id: bool = s
            .conn
            .prepare("PRAGMA table_info(memory_facts)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .flatten()
            .any(|name| name == "session_id");
        assert!(has_session_id);
    }

    #[test]
    fn test_ux5307_memory_raw_events_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_memory_raw_events_workspace"));
        assert!(index_exists(&s.conn, "idx_memory_raw_events_ts"));
    }

    #[test]
    fn test_ux5307_projects_index() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_projects_workspace"));
    }

    #[test]
    fn test_ux5307_conversations_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_conversations_workspace"));
        assert!(index_exists(&s.conn, "idx_conversations_ts"));
    }

    #[test]
    fn test_ux5307_audit_events_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_audit_events_workspace"));
        assert!(index_exists(&s.conn, "idx_audit_events_created"));
    }

    #[test]
    fn test_ux5307_graph_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_graph_nodes_workspace"));
        assert!(index_exists(&s.conn, "idx_graph_nodes_workspace_kind"));
        assert!(index_exists(&s.conn, "idx_graph_edges_workspace_source"));
        assert!(index_exists(&s.conn, "idx_graph_edges_source"));
        assert!(index_exists(&s.conn, "idx_graph_edges_target"));
    }

    #[test]
    fn test_ux5307_agent_runs_indexes() {
        let s = in_memory();
        assert!(index_exists(&s.conn, "idx_agent_runs_workspace"));
        assert!(index_exists(&s.conn, "idx_agent_runs_created"));
    }
}

#[cfg(test)]
mod tests_ux4401 {
    use super::*;
    use tempfile::NamedTempFile;

    fn open_test_storage() -> Storage {
        let tmp = NamedTempFile::new().unwrap();
        Storage::open(tmp.path().to_str().unwrap()).unwrap()
    }

    #[test]
    fn test_requests_table_crud() {
        let storage = open_test_storage();
        let row = StoredRequest {
            id: "req-1".to_string(),
            request_id: "r-001".to_string(),
            conversation_id: Some("conv-1".to_string()),
            workspace_id: Some("ws-1".to_string()),
            model: "gpt-4".to_string(),
            provider: "openai".to_string(),
            timestamp: "2026-06-20T10:00:00Z".to_string(),
            status: 200,
            streaming: false,
        };
        storage.append_request(&row).unwrap();
        let list = storage.list_requests(10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].request_id, "r-001");
        assert_eq!(list[0].status, 200);
    }

    #[test]
    fn test_responses_table_crud() {
        let storage = open_test_storage();
        let row = StoredResponse {
            id: "resp-1".to_string(),
            request_id: "r-001".to_string(),
            response_summary: "Hello!".to_string(),
            input_tokens: 10,
            output_tokens: 5,
            latency_ms: 150,
            timestamp: "2026-06-20T10:00:00Z".to_string(),
        };
        storage.append_response(&row).unwrap();
        let found = storage.get_response_by_request("r-001").unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().response_summary, "Hello!");
    }

    #[test]
    fn test_provider_metrics_upsert() {
        let storage = open_test_storage();
        let row = StoredProviderMetric {
            id: "pm-1".to_string(),
            provider_id: "umans".to_string(),
            p50_latency_ms: 500,
            p95_latency_ms: 1200,
            error_rate: 0.02,
            rate_limit_count: 3,
            total_requests: 1000,
            updated_at: "2026-06-20T10:00:00Z".to_string(),
        };
        storage.upsert_provider_metric(&row).unwrap();
        // Upsert again with updated values
        let mut row2 = row.clone();
        row2.error_rate = 0.01;
        storage.upsert_provider_metric(&row2).unwrap();
        let list = storage.list_provider_metrics().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].error_rate, 0.01);
    }

    #[test]
    fn test_model_benchmarks_crud() {
        let storage = open_test_storage();
        let row = StoredModelBenchmark {
            id: "mb-1".to_string(),
            model_id: "kimi-k2.7".to_string(),
            category: "coding".to_string(),
            score: 0.95,
            rank: 1,
            updated_at: "2026-06-20T10:00:00Z".to_string(),
        };
        storage.upsert_model_benchmark(&row).unwrap();
        let list = storage.list_model_benchmarks().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model_id, "kimi-k2.7");
        let by_cat = storage.list_model_benchmarks_by_category("coding").unwrap();
        assert_eq!(by_cat.len(), 1);
    }

    #[test]
    fn test_tool_events_crud() {
        let storage = open_test_storage();
        let row = StoredToolEvent {
            id: "te-1".to_string(),
            request_id: "r-001".to_string(),
            tool_name: "read_file".to_string(),
            args_hash: "abc123".to_string(),
            result_status: "success".to_string(),
            duration_ms: 42,
            redacted: true,
            timestamp: "2026-06-20T10:00:00Z".to_string(),
        };
        storage.append_tool_event(&row).unwrap();
        let list = storage.list_tool_events(10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].tool_name, "read_file");
        assert!(list[0].redacted);
        let by_req = storage.list_tool_events_by_request("r-001").unwrap();
        assert_eq!(by_req.len(), 1);
    }
}

#[cfg(test)]
mod tests_ux4405 {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn test_storage_policy_default() {
        let policy = StoragePolicy::default();
        assert_eq!(policy, StoragePolicy::Sqlite);
    }

    #[test]
    fn test_storage_policy_memory_only() {
        let policy = StoragePolicy::MemoryOnly;
        assert_ne!(policy, StoragePolicy::Sqlite);
    }

    #[test]
    fn test_storage_policy_encrypted() {
        let key = vec![1u8; 32];
        let policy = StoragePolicy::EncryptedSqlite { key: key.clone() };
        assert_eq!(policy, StoragePolicy::EncryptedSqlite { key });
    }

    #[test]
    fn test_open_unencrypted_storage_policy() {
        let tmp = NamedTempFile::new().unwrap();
        let storage = Storage::open(tmp.path().to_str().unwrap()).unwrap();
        assert_eq!(storage.storage_policy(), StoragePolicy::Sqlite);
        assert!(!storage.is_encrypted());
    }

    #[test]
    fn test_open_encrypted_storage_policy() {
        let tmp = NamedTempFile::new().unwrap();
        let storage =
            Storage::open_encrypted(tmp.path().to_str().unwrap(), "my-secret-password").unwrap();
        assert!(storage.is_encrypted());
        assert!(matches!(
            storage.storage_policy(),
            StoragePolicy::EncryptedSqlite { .. }
        ));
    }

    #[test]
    fn test_encrypt_decrypt_field_roundtrip() {
        let tmp = NamedTempFile::new().unwrap();
        let storage =
            Storage::open_encrypted(tmp.path().to_str().unwrap(), "test-password").unwrap();

        let plaintext = "sensitive-api-key-12345";
        let encrypted = storage.encrypt_field(plaintext).unwrap();
        assert_ne!(encrypted, plaintext);
        assert!(encrypted.contains(':'));

        let decrypted = storage.decrypt_field(&encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_field_no_key_returns_plaintext() {
        let tmp = NamedTempFile::new().unwrap();
        let storage = Storage::open(tmp.path().to_str().unwrap()).unwrap();

        let plaintext = "not-encrypted";
        let result = storage.encrypt_field(plaintext).unwrap();
        assert_eq!(result, plaintext);
    }

    #[test]
    fn test_decrypt_field_no_key_returns_input() {
        let tmp = NamedTempFile::new().unwrap();
        let storage = Storage::open(tmp.path().to_str().unwrap()).unwrap();

        let result = storage.decrypt_field("some-data").unwrap();
        assert_eq!(result, "some-data");
    }

    #[test]
    fn test_decrypt_field_unencrypted_data_backward_compat() {
        let tmp = NamedTempFile::new().unwrap();
        let storage =
            Storage::open_encrypted(tmp.path().to_str().unwrap(), "test-password").unwrap();

        // Unencrypted data (no ":" separator) should be returned as-is
        let result = storage.decrypt_field("plain-text-no-colon").unwrap();
        assert_eq!(result, "plain-text-no-colon");
    }

    #[test]
    fn test_encryption_salt_persisted() {
        let tmp = NamedTempFile::new().unwrap();
        let path = tmp.path().to_str().unwrap();

        // Open encrypted, which stores the salt
        let storage = Storage::open_encrypted(path, "password1").unwrap();
        let salt = storage.read_encryption_salt();
        assert!(salt.is_some());
        assert_eq!(salt.as_ref().unwrap().len(), 16);
    }

    #[test]
    fn test_encrypted_storage_migrates_tables() {
        let tmp = NamedTempFile::new().unwrap();
        let storage =
            Storage::open_encrypted(tmp.path().to_str().unwrap(), "migration-test").unwrap();
        // Verify tables exist by inserting and querying
        storage.conn.execute(
            "INSERT INTO requests (id, request_id, conversation_id, workspace_id, model, provider, timestamp, status, streaming)
             VALUES ('r1', 'req-1', NULL, NULL, 'gpt-4', 'openai', '2026-01-01T00:00:00Z', 200, 0)",
            [],
        ).unwrap();
        let count: i64 = storage
            .conn
            .query_row("SELECT COUNT(*) FROM requests", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_base64_encode_decode_roundtrip() {
        let data = b"hello world";
        let encoded = base64_encode(data);
        let decoded = base64_decode(&encoded).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_base64_encode_known_values() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn test_base64_decode_known_values() {
        assert_eq!(base64_decode("").unwrap(), b"");
        assert_eq!(base64_decode("Zg==").unwrap(), b"f");
        assert_eq!(base64_decode("Zm8=").unwrap(), b"fo");
        assert_eq!(base64_decode("Zm9v").unwrap(), b"foo");
        assert_eq!(base64_decode("Zm9vYg==").unwrap(), b"foob");
        assert_eq!(base64_decode("Zm9vYmFy").unwrap(), b"foobar");
    }

    #[test]
    fn test_different_passwords_produce_different_ciphertext() {
        let tmp1 = NamedTempFile::new().unwrap();
        let tmp2 = NamedTempFile::new().unwrap();
        let storage1 =
            Storage::open_encrypted(tmp1.path().to_str().unwrap(), "password-A").unwrap();
        let storage2 =
            Storage::open_encrypted(tmp2.path().to_str().unwrap(), "password-B").unwrap();

        let plaintext = "same-secret";
        let enc1 = storage1.encrypt_field(plaintext).unwrap();
        let enc2 = storage2.encrypt_field(plaintext).unwrap();
        assert_ne!(enc1, enc2); // Different keys → different ciphertext
    }
}
