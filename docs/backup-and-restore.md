# Backup & Restore Guide

*Last updated: 2026-06-13*

Brainiak provides a built-in backup and restore system that protects your workspace memory, knowledge base, and configuration using strong encryption and efficient compression.

---

## How Backups Work

Each backup is a self-contained archive with the following layers:

| Layer | Technology | Purpose |
|-------|------------|---------|
| Encryption | AES-256-GCM | Protect data at rest with a device-bound key |
| Compression | zstd | Reduce archive size with fast compression |
| Manifest | JSON | Track files, versions, and integrity hashes |
| Device key | Hardware-derived or env secret | Uniquely tie the archive to your device |

The device key is derived via **Argon2id** from your master password and is used to encrypt the AES-256-GCM key that secures the archive. This means:

- Backups can only be restored with the same master password.
- The manifest includes SHA-256 hashes of every file for integrity verification.
- Compression with zstd keeps backups small while remaining fast.
- AES-256-GCM provides authenticated encryption — tampered backups are detected immediately.

---

## Setup

Before creating your first backup, run the setup command:

```bash
brainiak backup setup
```

This will:

1. Generate or confirm your device key.
2. Create the default backup directory (`~/.brainiak/backups`).
3. Write a local configuration file with your preferences.

You can also specify a custom backup directory:

```bash
brainiak backup setup --path /mnt/external/brainiak-backups
```

---

## Creating a Backup

### Run a backup

```bash
brainiak backup run
```

This creates a timestamped archive in your configured backup directory. The default includes all workspace memory, global knowledge, and agent profiles.

### Dry-run (test what would be included)

```bash
brainiak backup test
```

Shows the list of files that would be archived without writing anything to disk.

### List existing backups

```bash
brainiak backup list
```

Displays all local backups with timestamp, size, and integrity status.

---

## Restoring a Backup

To restore from a backup archive:

```bash
brainiak backup restore <backup-id>
```

Where `<backup-id>` is the timestamp or name shown by `brainiak backup list`.

**Important:**

- Restoring overwrites current workspace data. Use with caution.
- The device key must match the one used during backup creation.
- The manifest is verified before any files are written.

To restore to a different path (non-destructive):

```bash
brainiak backup restore <backup-id> --output ./restored-workspace
```

---

## Backup Contents

The following table shows what is included and excluded by default:

| Category | Included | Excluded |
|----------|----------|----------|
| Workspace memory (`/memories/workspace/`) | ✅ Yes | — |
| Global knowledge (`/memories/global/`) | ✅ Yes | — |
| Agent profiles (`AGENTS.md`, `.github/copilot-instructions.md`, etc.) | ✅ Yes | — |
| Session memory (`/memories/session/`) | ❌ No | Excluded (ephemeral) |
| Logs and temporary files | ❌ No | Excluded |
| `.env`, `.ssh`, credential files | ❌ No | Never included for security |
| Build artifacts (`node_modules/`, `target/`, etc.) | ❌ No | Excluded |

You can override exclusions with the `--include` flag:

```bash
brainiak backup run --include session --include logs
```

---

## Cloud Sync

Brainiak supports pushing backups to and pulling from cloud storage for off-site redundancy.

### Key Management

- **Key derivation**: Argon2id (memory-hard, resistant to GPU/ASIC attacks)
- **Storage**: Keys are never written to disk in plaintext
- **Windows protection**: The key file permissions are restricted via `icacls` to the owner only
- **Rotation**: Re-run `brainiak backup setup` to derive a new key with a new password

### Setup cloud sync

```bash
brainiak sync setup --provider s3 --bucket my-brainiak-backups
```

Supported providers: `s3`, `gcs`, `azure`, `r2`.

### Push a backup to cloud

```bash
brainiak sync push <backup-id>
```

### Pull a backup from cloud

```bash
brainiak sync pull <backup-id>
```

### Check sync status

```bash
brainiak sync status
```

Shows which local backups are mirrored in the cloud and highlights any missing or out-of-date archives.

---

## Best Practices

| Practice | Recommendation |
|----------|----------------|
| Backup frequency | Run `brainiak backup run` daily via cron or scheduler |
| Cloud redundancy | Always `sync push` after local backups |
| Device key backup | Store the key in a password manager or hardware token |
| Test restores | Run `brainiak backup restore` on a separate path monthly |
| Monitor size | Use `brainiak backup list` to watch for unexpected growth |
| Exclude secrets | Never add `--include` for credential files |

---

## Troubleshooting

> **See the [Troubleshooting Guide](troubleshooting.md) for a comprehensive list of common issues and solutions.**

| Symptom | Cause | Solution |
|---------|-------|----------|
| `Device key mismatch` | Restore on different machine without key | Copy the device key to the new machine or use the same secret env var |
| `Manifest hash mismatch` | File corruption during backup or storage | Re-run `brainiak backup run` and verify with `brainiak backup test` |
| `Backup too large` | Build artifacts or logs included | Re-run with default exclusions or add `.brainiakignore` patterns |
| `Sync push failed` | Missing credentials or bucket permissions | Run `brainiak sync setup` again and verify provider credentials |
| `Restore overwrites current data` | Missing `--output` flag | Always use `--output` for non-destructive restore, or back up current state first |
| `Backup list is empty` | No backups created yet, or wrong path | Run `brainiak backup setup` to confirm the backup directory |

---

*For additional help, run `brainiak backup --help` or `brainiak sync --help`.*
