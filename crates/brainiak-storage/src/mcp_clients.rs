use crate::{Storage, StoredMcpClient};
use anyhow::Result;
use rusqlite::params;

impl Storage {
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
}
