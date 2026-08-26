# Multi-Device Sync

Sync moves workspace memory between Brainiak instances through a database owned and configured by the user. It is not the same feature as encrypted backup.

## Providers

The current `SyncProvider` implementations are:

| Provider      | Transport/data store      |
| ------------- | ------------------------- |
| `supabase`    | PostgreSQL REST/PostgREST |
| `turso`       | libSQL/SQLite HTTP        |
| `neon`        | PostgreSQL HTTP           |
| `planetscale` | MySQL HTTP                |
| `mongo_atlas` | MongoDB Data API          |

Sync payloads contain episodes, facts, events, a timestamp, and a schema version. Supported conflict strategies are `last_write_wins`, `local_wins`, and `remote_wins`.

## Configure a workspace

```bash
brainiak sync setup \
  --workspace my-project \
  --provider supabase \
  --url https://example.supabase.co \
  --api-key env:SUPABASE_SERVICE_ROLE_KEY \
  --database postgres \
  --conflict-strategy last_write_wins
```

The API key can be a literal value, `env:VARIABLE`, or `keychain:NAME`. The current resolver handles environment references; keychain references require the authentication integration and may return an explicit unsupported error in this layer.

## Push, pull, and status

```bash
brainiak sync push --workspace my-project
brainiak sync pull --workspace my-project
brainiak sync pull --workspace my-project --since 2026-08-01T00:00:00Z
brainiak sync status --workspace my-project
brainiak sync schema --provider supabase
```

Run the schema command and apply the provider-specific output before the first push. Credentials and database access policy remain the user's responsibility.

## Security boundary

Brainiak sends memory records to the configured endpoint when push/pull is requested. Review the provider URL, credential scope, workspace contents, and conflict strategy before enabling sync. Sync does not upload source files unless they are already represented in the memory records being synchronized.
