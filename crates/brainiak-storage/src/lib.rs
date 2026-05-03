use anyhow::Result;
use brainiak_core::{RuntimeMode, StorageMode, Workspace};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};

pub struct Storage {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct OnlineStorageConfig {
    pub provider: String,
    pub accepted_risks: bool,
    pub conflict_strategy: String,
}

impl Storage {
    pub fn open(path: &str) -> Result<Self> {
        let conn = Connection::open(path)?;
        let storage = Self { conn };
        storage.migrate()?;
        Ok(storage)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            "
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
            ",
        )?;
        Ok(())
    }

    pub fn put_config(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_config(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_config(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare("SELECT value FROM app_config WHERE key=?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_user(&self, hash: &str, recovery_key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM users", [])?;
        self.conn.execute(
            "INSERT INTO users(password_hash,recovery_key) VALUES (?1,?2)",
            params![hash, recovery_key],
        )?;
        Ok(())
    }

    pub fn get_user_hash(&self) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare("SELECT password_hash FROM users LIMIT 1")?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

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
                roots: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(2)?).unwrap_or_default(),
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

    pub fn set_workspace_mode(&self, workspace_id: &str, storage_mode: StorageMode) -> Result<()> {
        self.conn.execute(
            "UPDATE workspaces SET storage_mode=?1 WHERE id=?2",
            params![serde_json::to_string(&storage_mode)?, workspace_id],
        )?;
        Ok(())
    }

    pub fn save_online_storage_config(&self, cfg: &OnlineStorageConfig) -> Result<()> {
        self.put_config("online_storage_provider", &cfg.provider)?;
        self.put_config("online_storage_accepted_risks", if cfg.accepted_risks { "true" } else { "false" })?;
        self.put_config("online_storage_conflict_strategy", &cfg.conflict_strategy)?;
        Ok(())
    }
}
