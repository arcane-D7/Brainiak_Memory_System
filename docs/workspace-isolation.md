# Workspace Isolation

Brainiak isolates data by workspace. Each workspace corresponds to one project on disk, with its own index, memory, graph, and policy settings.

## Workspace Structure

```
~/.brainiak/
  auth.db                    # SQLite: all workspaces, memory, providers, audit, graph, backups
  secrets/
    backup.key               # AES-256 device key (local only)
  workspaces/
    {workspace_id}/
      index.json             # File index + symbol table
      cache/
        file_hashes.json     # Incremental hash cache
      memory.json            # Mirror of SQLite memory tables (JSON)
      graph.json             # Knowledge graph export (optional)
```

## Data Isolation Guarantees

- **SQLite tables:** Every workspace-scoped table has a `workspace_id` column with a `NOT NULL` foreign key to `workspaces.id`.
- **WAL mode:** Readers never block writers. Concurrent workspace operations are safe.
- **Index cache:** Each workspace maintains its own file hash cache. Rebuilding one workspace does not invalidate another.

## Multi-Project Workspaces

A single workspace can track multiple related projects via the `project_paths` mechanism:

```bash
# Add a second path to an existing workspace
brainiak workspace add-path my-app --path /path/to/shared-lib
```

Both directories are indexed into the same workspace index. Graph connections between files in different paths are computed normally. This is useful for monorepos or frontend+backend pairs.

## Project Scoping

When a workspace has multiple paths, the indexer respects `.gitignore` in each path and supports `.brainiakignore` files for project-specific exclusions.

## API

| Method | Endpoint | Description |
|--------|----------|-------------|
| `POST` | `/api/v1/workspaces` | Create workspace |
| `GET` | `/api/v1/workspaces` | List all workspaces |
| `GET` | `/api/v1/workspaces/{id}` | Get workspace details |
| `DELETE` | `/api/v1/workspaces/{id}` | Delete workspace (and all its data) |

## CLI

```bash
brainiak workspace create my-app --path /absolute/path/to/project
brainiak workspace list
brainiak workspace status my-app
brainiak workspace add-path my-app --path /another/path
brainiak workspace set-mode my-app --mode standard
brainiak workspace delete my-app --force    # deletes index + memory
```

## Notes

- Deleting a workspace removes its SQLite rows (cascading delete) but **does not** delete the on-disk project files.
- The `online_only` storage mode is not yet implemented; all workspaces currently use `local_only` or `local_plus_backup`.
