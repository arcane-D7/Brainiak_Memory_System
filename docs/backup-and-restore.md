# Backup and Restore

## Local backup model

The backup implementation in `crates/brainiak-backup/src/lib.rs`:

1. Serializes the workspace memory payload.
2. Compresses it with zstd level 3.
3. Encrypts it with AES-256-GCM.
4. Stores a manifest with a ciphertext hash and nonce.

The key is a random 32-byte device key stored as Base64 in:

```text
~/.brainiak/secrets/backup.key
```

It is not derived from the master password with Argon2id and is not stored in SQLite. Losing this file prevents restore. Unix permissions are restricted to owner read/write; Windows uses `icacls` to restrict the file to the current user.

## CLI

```bash
brainiak backup setup --provider <provider>
brainiak backup test
brainiak backup run --workspace <workspace-id>
brainiak backup list
brainiak backup restore --workspace <workspace-id>
```

The CLI restore command uses the workspace's latest/local backup flow. The REST API also supports:

- `POST /api/v1/backup/run` with `{ "workspace_id": "..." }`.
- `GET /api/v1/backup/{workspace-id}/list`.
- `POST /api/v1/backup/{workspace-id}/restore` with optional `{ "backup_id": "..." }`.

## Backup providers

The backup crate contains local, Supabase storage, S3, Cloudflare R2, Azure Blob, and Google Cloud Storage provider implementations. These are backup destinations and are separate from the memory sync providers.

## Sync is different

`brainiak sync` synchronizes episodes, facts, and events through a user-owned database. It supports Supabase, Turso, Neon, PlanetScale, and MongoDB Atlas. See [sync-guide.md](sync-guide.md).

## Operational guidance

- Keep a protected copy of `backup.key` with the encrypted backups.
- Test restore on a disposable workspace before relying on a backup.
- Do not place the key in a repository or remote model prompt.
- A backup protects the current memory payload; it is not a substitute for source-code version control.
