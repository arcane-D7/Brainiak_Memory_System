# Workspace Isolation

A workspace is a named set of one or more root paths with its own index, memory scope, graph, projects, policies, and runtime/storage modes.

## Create and manage workspaces

```bash
brainiak workspace create my-project --path /absolute/path/to/project
brainiak workspace add-path my-project --path /absolute/path/to/shared-library
brainiak workspace list
brainiak workspace status my-project
brainiak workspace set-mode my-project --storage local_plus_backup
brainiak workspace delete my-project --force
```

Storage modes are `local_only`, `local_plus_backup`, and `online_only`. Runtime modes are `deterministic_only`, `external_ide_subagent`, `local_micro_agent`, and `hybrid`.

Deleting a workspace removes Brainiak-managed data; it does not delete the source directories listed in the workspace roots.

## Data layout

```text
~/.brainiak/
  auth.db
  workspaces/<id>/
    index.json
    file_hashes.json
    memory.json
  global/
  logs/
  secrets/
  backups/
```

The SQLite database remains the shared persistence layer for workspaces, providers, memory, audit events, graphs, projects, and settings. `memory.json` and `index.json` are workspace-local artifacts used by the CLI and MCP cache paths.

## Multi-project scope

Use `workspace add-path` for multiple roots and `project add` for explicit project metadata. Indexing applies Git ignore rules and `.brainiakignore` per root. MCP requests can provide `project_id`; otherwise the server can infer the project from a registered root and `_proxy_cwd`.

## Security boundary

Workspace IDs are routing and persistence scopes, not a replacement for OS file permissions. Keep roots precise, avoid registering a broad home directory, and use workspace policies to restrict tools, providers, protected paths, and remote access.
