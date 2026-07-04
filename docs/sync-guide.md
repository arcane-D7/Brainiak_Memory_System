# Brainiak Sync Guide

> Multi-device sync via **user-owned cloud databases**. Brainiak never hosts or
> has access to your actual memory data. Each provider maps memory episodes,
> facts, and events to tables/documents in **your** database using that provider's
> HTTP API.

---

## Table of Contents

- [Overview](#overview)
- [Architecture](#architecture)
- [Provider Comparison](#provider-comparison)
- [Common CLI Commands](#common-cli-commands)
- [Supabase (PostgreSQL REST)](#1-supabase-postgresql-rest)
- [Turso / libsql (SQLite HTTP)](#2-turso--libsql-sqlite-http)
- [Neon (serverless PostgreSQL HTTP)](#3-neon-serverless-postgresql-http)
- [PlanetScale (MySQL HTTP)](#4-planetscale-mysql-http)
- [MongoDB Atlas (Data API)](#5-mongodb-atlas-data-api)
- [Conflict Strategies](#conflict-strategies)
- [Secret Resolution](#secret-resolution)
- [Troubleshooting](#troubleshooting)
- [FAQ](#faq)

---

## Overview

The Brainiak sync system lets you synchronise memory data (episodes, facts,
events) across multiple devices. You bring your own cloud database credentials
— Brainiak never stores or has access to your data.

**Key concepts:**

- **Provider** — a cloud database service (Supabase, Turso, Neon, PlanetScale,
  MongoDB Atlas).
- **SyncConfig** — a per-workspace configuration stored in the local
  `app_config` table. Defines which provider to use, the database URL, and
  authentication.
- **SyncPayload** — a serialised snapshot of a workspace's memory containing
  episodes, facts, and events with a schema version and timestamp.
- **Conflict strategy** — determines how conflicting data is resolved during
  sync (last-write-wins, local-wins, remote-wins).

---

## Architecture

```
┌─────────────┐     push / pull      ┌──────────────────┐
│   Device A   │ ──────────────────▶  │  Cloud Database   │
│  (Brainiak)  │ ◀──────────────────  │  (your provider)  │
└─────────────┘     SyncPayload       └──────────────────┘
┌─────────────┐                       ┌──────────────────┐
│   Device B   │ ──────────────────▶  │  Cloud Database   │
│  (Brainiak)  │ ◀──────────────────  │  (shared tables)  │
└─────────────┘                       └──────────────────┘
```

Each provider implements the `SyncProvider` trait:

```rust
#[async_trait]
pub trait SyncProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn push(&self, workspace_id: &str, data: &SyncPayload) -> Result<SyncStats>;
    async fn pull(&self, workspace_id: &str, since: Option<&str>) -> Result<SyncPayload>;
    async fn status(&self, workspace_id: &str) -> Result<SyncStatus>;
}
```

---

## Provider Comparison

| Feature                | Supabase   | Turso      | Neon       | PlanetScale | MongoDB Atlas |
|------------------------|------------|------------|------------|-------------|---------------|
| **Database type**      | PostgreSQL | SQLite     | PostgreSQL | MySQL 8.0   | MongoDB (NoSQL) |
| **Auth method**        | API key / Bearer token | Auth token | Password / connection string | Service token (Basic auth) | Data API key |
| **Upsert support**     | `resolution=merge-duplicates` | `INSERT OR REPLACE` | `ON CONFLICT DO UPDATE` | `ON DUPLICATE KEY UPDATE` | `upsert: true` |
| **Free tier**          | 500 MB     | 500 MB (9 DBs) | 0.5 GB   | 1 GB (1 dev branch) | 512 MB (M0) |
| **Schema required**    | SQL tables | SQL tables | SQL tables | SQL tables | Auto-created (no DDL) |
| **Incremental pull**   | `created_at >` filter | `WHERE created_at >` | `WHERE created_at >` | `WHERE created_at >` | `$gt` filter |
| **Rate limits**        | 50 req/s (free) | 50 req/min | 100 req/s | Varies by plan | 100 req/min (free) |

---

## Common CLI Commands

```bash
# Configure sync for a workspace
brainiak sync setup --workspace my_workspace --provider supabase

# Get schema SQL for a provider
brainiak sync schema --provider supabase

# Push local data to remote
brainiak sync push --workspace my_workspace

# Pull remote data since last sync
brainiak sync pull --workspace my_workspace

# Pull full remote data (ignore timestamp)
brainiak sync pull --workspace my_workspace --since "2025-01-01T00:00:00Z"

# Check sync status
brainiak sync status --workspace my_workspace
```

---

## 1. Supabase (PostgreSQL REST)

### Setup instructions

1. Create a [Supabase project](https://supabase.com/dashboard) (free tier: 500 MB).
2. Go to **Project Settings → API** and copy the Project URL and `anon` / `service_role` key.
3. Open the **SQL Editor** and run the schema SQL (see below).
4. Configure Brainiak sync:
   ```bash
   brainiak sync setup --workspace my_workspace --provider supabase
   ```

### Configuration YAML

The `SyncConfig` is stored in the local `app_config` table. The equivalent
YAML representation for the CLI would be:

```yaml
# brainiak.providers.yaml — sync section
sync:
  supabase_example:
    provider: supabase
    url: "https://abcproject.supabase.co"
    api_key_ref: "env:SUPABASE_SERVICE_ROLE_KEY"
    database_name: "postgres"
    conflict_strategy: "last_write_wins"
```

### Authentication

- **`api_key_ref`**: use `env:SUPABASE_SERVICE_ROLE_KEY` (reads from env var)
  or `keychain:SUPABASE_KEY` (via system keychain).
- The same key is sent in both the `apikey` header and `Authorization: Bearer`
  header.

### Database schema

Run this in the Supabase SQL Editor **once** per project:

```sql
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

-- Optional: Row Level Security (RLS)
-- ALTER TABLE brainiak_episodes ENABLE ROW LEVEL SECURITY;
-- CREATE POLICY "workspace_isolation" ON brainiak_episodes
--   USING (workspace_id = current_setting('app.workspace_id'));
```

### Rate limits

- Free tier: 50 requests/second.
- Pro tier: 250 requests/second.
- Large writes (many rows per request) may time out. Consider batching.

### Limitations

- Max request body size: 10 MB (free), 100 MB (pro).
- Row-level security must be configured in Supabase, not in Brainiak.
- Embedding vectors are stored as `FLOAT[]` — not yet queryable via sync.

### Troubleshooting

| Symptom | Likely cause | Fix |
|---------|-------------|-----|
| `401 Unauthorized` | Invalid or expired API key | Check `SUPABASE_SERVICE_ROLE_KEY` env var |
| `404 Not Found` | Wrong project URL | Verify URL matches Project Settings → API |
| `relation "brainiak_episodes" does not exist` | Schema not created | Run the SQL schema in Supabase SQL Editor |
| `P0001: new row violates row-level security` | RLS policy blocks write | Disable RLS or configure proper policies |

---

## 2. Turso / libsql (SQLite HTTP)

### Setup instructions

1. Install the [Turso CLI](https://docs.turso.tech/reference/turso-cli):
   ```bash
   curl -sSfL https://get.tur.so/install.sh | bash
   ```
2. Create a database:
   ```bash
   turso auth login
   turso db create brainiak-sync
   ```
3. Create an auth token:
   ```bash
   turso db tokens create brainiak-sync --expiration 0  # never expires
   ```
4. Get the HTTP URL:
   ```bash
   turso db show brainiak-sync
   ```
   The HTTP URL is listed as `http_url` (e.g. `https://brainiak-sync.turso.io`).
5. Run the schema:
   ```bash
   turso db shell brainiak-sync < docs/sync-schema.sql
   ```
6. Set environment variable:
   ```bash
   set TURSO_AUTH_TOKEN="your-token-here"
   ```

### Configuration YAML

```yaml
sync:
  turso_example:
    provider: turso
    url: "https://brainiak-sync.turso.io"
    api_key_ref: "env:TURSO_AUTH_TOKEN"
    database_name: "brainiak-sync"
    conflict_strategy: "last_write_wins"
```

> **Note:** Also accepts `libsql` as provider key (alias).

### Authentication

- Use **auth tokens** created via the Turso CLI (`turso db tokens create`).
- Token format: Base64-encoded JWT.
- Sent as `Authorization: Bearer <token>`.
- Set as `env:TURSO_AUTH_TOKEN` in `api_key_ref`.

### Database schema

```sql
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
```

### Rate limits

- Free tier: 50 requests/minute.
- Scale plan: 10,000 requests/minute.
- The HTTP pipeline API batches multiple statements in one request, reducing
  the effective RPS cost per sync operation.

### Limitations

- SQLite has no native JSON column type — themes and payload are stored as text.
- No vector support in SQLite.
- Max pipeline request size: 10 MB.
- No Row-Level Security — filter by `workspace_id` in queries.

### Troubleshooting

| Symptom | Likely cause | Fix |
|---------|-------------|-----|
| `401 Unauthorized` | Invalid or expired auth token | Run `turso db tokens create` again |
| `404 Not Found` | Wrong database URL | Check URL from `turso db show` |
| `no such table: brainiak_episodes` | Schema not created | Run schema via `turso db shell` |
| Pipeline fails with `413` | Request too large | Reduce batch size (sync fewer rows) |

---

## 3. Neon (serverless PostgreSQL HTTP)

### Setup instructions

1. Create a [Neon project](https://neon.tech) (free tier: 0.5 GB).
2. Go to **Connection Details** and find the **HTTP endpoint**:
   `https://{project-id}.{region}.aws.neon.tech`
3. Copy the **connection string** or **password** from the Neon dashboard.
4. Run the schema in the Neon **SQL Editor** (same PostgreSQL schema as Supabase).
5. Configure Brainiak sync:
   ```bash
   brainiak sync setup --workspace my_workspace --provider neon
   ```

### Configuration YAML

```yaml
sync:
  neon_example:
    provider: neon
    url: "https://project-id.us-east-2.aws.neon.tech"
    api_key_ref: "env:NEON_DATABASE_URL"
    database_name: "neondb"
    conflict_strategy: "last_write_wins"
```

### Authentication

- **Option A (connection string)**: Set `api_key_ref` to `env:NEON_DATABASE_URL`
  where the env var contains the full `postgres://user:password@host/db` string.
  The password portion is extracted automatically for the Bearer token.
- **Option B (direct token)**: Set `api_key_ref` to `env:NEON_API_TOKEN`.
- The auth header is always `Authorization: Bearer <token>`.
- Also sends the `Neon-Connection-String: ""` header (empty string = use
  default connection from the HTTP endpoint).

### Database schema

Use the same PostgreSQL schema as [Supabase](#database-schema). The `POSTGRES_SCHEMA_SQL`
constant in code covers both Supabase and Neon.

### Rate limits

- Free tier: 100 requests/second.
- Pro tier: 1,000 requests/second.
- Each sync push/pull sends one HTTP request per row — be mindful of bulk
  operations.

### Limitations

- Neon's serverless HTTP driver has a per-request timeout of ~30 seconds.
- Each statement runs as a separate SQL query (no pipelining).
- No row-level security on Neon HTTP endpoint.
- Embedding vectors (`FLOAT[]`) are supported but not queryable via sync.

### Troubleshooting

| Symptom | Likely cause | Fix |
|---------|-------------|-----|
| `401 Unauthorized` | Invalid password/token | Check `NEON_DATABASE_URL` env var |
| `400 Bad Request` | Malformed SQL or missing schema | Run schema SQL in Neon editor first |
| Connection timeout | Neon project is paused on free tier | Open Neon dashboard to wake it |
| `relation "brainiak_episodes" does not exist` | Schema not created | Open Neon SQL Editor and run DDL |

---

## 4. PlanetScale (MySQL HTTP)

### Setup instructions

1. Create a [PlanetScale account](https://planetscale.com) (free tier: 1 GB).
2. Create a database and a **development branch**:
   ```bash
   pscale db create brainiak-sync
   pscale branch create brainiak-sync main
   ```
3. Get the **database HTTP URL**:
   `https://main-{db_name}-{org}.connect.psdb.cloud`
4. Create a **service token** in PlanetScale UI: **Settings → Service tokens**.
   The token format is `org_name:token_value`.
5. Run the schema on your branch:
   ```bash
   pscale shell brainiak-sync main < docs/planetscale-schema.sql
   ```
6. Promote the branch (deploy request) when ready.
7. Configure sync.

### Configuration YAML

```yaml
sync:
  planetscale_example:
    provider: planetscale
    url: "https://main-brainiak-sync-myorg.connect.psdb.cloud"
    api_key_ref: "env:PLANETSCALE_TOKEN"
    database_name: "brainiak-sync"
    conflict_strategy: "last_write_wins"
```

### Authentication

- **Service tokens** from PlanetScale UI have the format `org_name:token_value`.
- The code splits on `:` and uses **HTTP Basic auth** (`Basic base64(org:token)`).
- Set as `env:PLANETSCALE_TOKEN` in `api_key_ref`.

### Database schema

```sql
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
```

### Rate limits

- Free tier: 10,000 row reads/hour, 10,000 row writes/hour.
- Scaler plan: 100,000+ row ops/hour.
- PlanetScale enforces **branching** — writes go through deploy requests for
  production branches.

### Limitations

- MySQL `JSON` column type has no built-in validation.
- PlanetScale schema changes require **deploy requests** (no direct DDL on
  production branches).
- `VARCHAR(64)` for IDs — longer IDs will be truncated.
- Pull is limited to 1,000 rows per table per query.
- No `REPLACE` / `INSERT OR REPLACE` (uses `INSERT ... AS new ON DUPLICATE KEY UPDATE`).

### Troubleshooting

| Symptom | Likely cause | Fix |
|---------|-------------|-----|
| `401 Unauthorized` | Invalid or revoked service token | Regenerate token in PlanetScale UI |
| `404` or connection refused | Wrong HTTP URL | Verify URL from PlanetScale dashboard |
| `ALTER TABLE` not allowed | Production branch is read-only | Create a deploy request |
| `Data too long for column 'id'` | ID exceeds VARCHAR(64) | Check memory item IDs |
| Schema changes blocked | Branch schema differs | Create a new deploy request |

---

## 5. MongoDB Atlas (Data API)

### Setup instructions

1. Create a [MongoDB Atlas cluster](https://cloud.mongodb.com) (free M0 tier:
   512 MB).
2. In Atlas UI, go to **Services → Data API** and enable it.
3. Create a **Data API key** and copy the API Key URL endpoint.
4. Whitelist your IP address in **Network Access**.
5. Configure Brainiak sync:
   ```bash
   brainiak sync setup --workspace my_workspace --provider mongo_atlas
   ```
6. **No DDL needed** — MongoDB creates collections automatically on first
   insert. But create indexes for performance (see below).

### Configuration YAML

```yaml
sync:
  mongo_atlas_example:
    provider: mongo_atlas
    url: "https://data.mongodb-api.com/app/myapp-endpoint/data/v1"
    api_key_ref: "env:MONGO_DATA_API_KEY"
    database_name: "brainiak"
    conflict_strategy: "last_write_wins"
```

> **Note:** Also accepts `mongodb` as provider key (alias).

### Authentication

- Use a **Data API key** created in MongoDB Atlas UI.
- Sent as the `api-key` header.
- Set as `env:MONGO_DATA_API_KEY` in `api_key_ref`.

### Schema

MongoDB is schema-less — collections are auto-created. However, add indexes
for performance in `mongosh` or Atlas UI:

```javascript
// Episode lookups by workspace
db.brainiak_episodes.createIndex({ workspace_id: 1, created_at: -1 });
// Fact lookups by workspace
db.brainiak_facts.createIndex({ workspace_id: 1 });
// Event lookups by workspace
db.brainiak_events.createIndex({ workspace_id: 1, created_at: -1 });
```

Document shape (snake_case keys — matches Rust structs):

```json
{
  "_id": "<ObjectId>",
  "id": "<memory-item-uuid>",
  "workspace_id": "<workspace-uuid>",
  "title": "Episode title",
  "summary": "Content...",
  "themes": ["theme1", "theme2"],
  "sensitivity": "normal",
  "created_at": "2025-06-01T12:00:00Z"
}
```

### Rate limits

- M0 free cluster: 100 requests/minute via Data API.
- M2+ clusters: 1,000+ requests/minute.
- Each document upsert counts as one write — bulk operations are not
  available via the Data API `updateOne` action.

### Limitations

- **No batch operations** — each document is upserted individually via
  `updateOne` with `upsert: true`.
- Pull is limited to 1,000 documents per collection.
- No text search across the Data API (use Atlas Search separately).
- The Data API endpoint must have IP whitelisting configured.
- Free M0 clusters can be paused after 60 minutes of inactivity.

### Troubleshooting

| Symptom | Likely cause | Fix |
|---------|-------------|-----|
| `401 Unauthorized` | Invalid Data API key | Regenerate key in Atlas UI |
| `403 Forbidden` | IP not whitelisted | Add your IP in Network Access |
| Endpoint not found | Wrong Data API URL | Check Services → Data API in Atlas |
| `timed out after ...` | Cluster paused on free tier | Wake cluster or upgrade plan |
| Collection not found | Wrong database name | Check `database_name` in config |

---

## Conflict Strategies

The `conflict_strategy` field in `SyncConfig` controls how the system handles
data conflicts when the same record exists in both local and remote storage.

| Strategy | Behaviour | When to use |
|----------|-----------|-------------|
| `last_write_wins` (default) | The most recent write (by timestamp) overwrites the older one. This is the default and safest strategy. | General use. |
| `local_wins` | Local data always overwrites remote data on push. Remote data is ignored on pull. | When you want to force a device as the primary source of truth. |
| `remote_wins` | Remote data always overwrites local data on pull. Local data is ignored on push. | When the cloud is the canonical source of truth. |

> **Note:** The actual conflict resolution varies by provider:
> - **Supabase**: Uses PostgREST's `resolution=merge-duplicates` (upsert by primary key).
> - **Turso**: Uses `INSERT OR REPLACE` (SQLite upsert).
> - **Neon**: Uses `ON CONFLICT(id) DO UPDATE` (PostgreSQL upsert).
> - **PlanetScale**: Uses `INSERT ... ON DUPLICATE KEY UPDATE` (MySQL upsert).
> - **MongoDB Atlas**: Uses `updateOne` with `upsert: true`.

---

## Secret Resolution

Credentials are never stored in config files or committed to Git. The
`api_key_ref` field supports three resolution schemes:

| Scheme | Example | Behaviour |
|--------|---------|-----------|
| `env:VAR_NAME` | `env:SUPABASE_SERVICE_ROLE_KEY` | Reads from the process environment variable. **Recommended.** |
| `keychain:NAME` | `keychain:SUPABASE_KEY` | Reads from the system keychain (requires the `brainiak-auth` crate). |
| literal value | (any other string) | Used as-is. **Not recommended** — avoid committing secrets. |

Example:

```yaml
sync:
  my_workspace:
    provider: supabase
    url: "https://abcproject.supabase.co"
    api_key_ref: "env:SUPABASE_SERVICE_ROLE_KEY"
    database_name: "postgres"
```

---

## Troubleshooting

### General

| Symptom | Likely cause | Fix |
|---------|-------------|-----|
| `unknown sync provider: '...'` | Provider name is misspelled | Use one of: `supabase`, `turso`, `libsql`, `neon`, `planetscale`, `mongo_atlas`, `mongodb` |
| `sync not configured for workspace` | Sync not set up | Run `brainiak sync setup --workspace <name> --provider <provider>` |
| `env var '...' not set` | Environment variable missing | Set the variable or use `keychain:` scheme |
| Push succeeds but nothing appears | Wrong workspace ID | Check that `workspace_id` matches in sync config and push call |
| Pull returns no data | No data created since `since` timestamp | Do a full pull (omit `--since`) |

### Connection

```bash
# Test provider reachability
brainiak sync status --workspace my_workspace

# Expected output:
# sync_status provider:supabase reachable:true workspace:my_workspace
```

### Data verification

After a push/pull, the system prints statistics:

```
sync_pushed episodes:12 facts:34 events:5
sync_pulled episodes:10 facts:28 events:3
```

If these counts are lower than expected, check:
1. Only non-empty payload items are transmitted.
2. Duplicate primary keys are merged/overwritten.
3. Pull queries filter by `workspace_id` — verify the value matches.

---

## FAQ

**Q: Does Brainiak have access to my data?**
A: No. You provide your own database credentials. Brainiak never hosts or
stores sync data.

**Q: Can I sync between multiple workspaces?**
A: Yes. Each workspace has its own `SyncConfig`. Configure sync per workspace.

**Q: Can I use multiple providers at the same time?**
A: Not per workspace. Each workspace maps to a single provider. You can use
different providers for different workspaces.

**Q: What happens if I change provider?**
A: The old provider's data remains in its database. A new sync config with a
different provider will push/pull from the new database. There is no automatic
migration between providers.

**Q: Does syncing work with the Brainiak Dashboard (React)?**
A: Sync is supported via the CLI (`brainiak sync push/pull`). Dashboard
integration is planned but not yet implemented.

**Q: What about WebDAV, S3, Google Drive, Dropbox, or local LAN sync?**
A: These are not currently implemented. The sync system is designed around
cloud-hosted SQL/NoSQL databases (Supabase, Turso, Neon, PlanetScale, MongoDB
Atlas). File-storage-based sync (S3, WebDAV) and local network sync may be
added in a future release.