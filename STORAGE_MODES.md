# Storage Modes

Brainiak supports three storage modes that control how workspace data is persisted.

| Mode | Description | Use When |
|------|-------------|----------|
| `local_only` | All data stored in local SQLite (`~/.brainiak/auth.db`) and local file system. No external cloud calls. | Default. Safe for all projects, especially sensitive codebases. |
| `local_plus_backup` | Local SQLite plus encrypted local backups. Backups are AES-256-GCM encrypted with a device-specific key. No cloud upload. | When you want recoverable local backups without cloud providers. |
| `online_only` | Not yet implemented. Reserved for future cloud-native storage backend. | Planned for a future release. Currently falls back to `local_only`. |

## How to Set

Set the storage mode when creating a workspace:

```bash
brainiak workspace create my-app --path /path/to/project --storage-mode local_plus_backup
```

Or change an existing workspace's mode via the dashboard or API.

## Notes

- `local_only` is the safest default and works without any network configuration.
- `local_plus_backup` requires a backup key to be generated once (stored at `~/.brainiak/secrets/backup.key`).
- `online_only` is a placeholder for a future cloud-native mode. It is not yet functional.
- The dashboard UI shows all three modes in the workspace settings dropdown.
