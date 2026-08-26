# REST API Reference

The management API is implemented in `crates/brainiak-api/src/lib.rs`.

## Server and authentication

Default address:

```text
http://127.0.0.1:7747
```

Start it with:

```bash
brainiak api --addr 127.0.0.1:7747
```

The API key is generated and stored in `~/.brainiak/auth.db`:

```bash
brainiak api-key
curl -H "Authorization: Bearer <key>" http://127.0.0.1:7747/api/v1/workspaces
```

The middleware exempts `/api/v1/health` and `/api/v1/local-key`. All other `/api/` paths require a global key or a valid workspace-specific key. `/api/v1/auth-status` and `/api/v1/version` are registered routes but are not middleware exemptions, so clients should send the Bearer key to them as well.

The default rate limit is 100 requests per minute per client key. `X-Forwarded-For` is only considered when `BRAINIAK_TRUSTED_PROXIES` is configured; otherwise the middleware uses `X-Real-IP` or `unknown`.

## Response conventions

Successful handlers return JSON. Errors are returned as JSON with an `error` string and HTTP 500 for application failures; missing or invalid authentication returns 401; rate exhaustion returns 429 with `retry_after_seconds`.

## Route catalog

The current router registers 62 route patterns. Methods shown below are the methods attached in the source.

### Health and metadata

| Method | Path                  | Auth | Purpose                             |
| ------ | --------------------- | ---- | ----------------------------------- |
| GET    | `/api/v1/health`      | No   | Liveness and package version        |
| GET    | `/api/v1/auth-status` | Yes  | Current mode and auth warnings      |
| GET    | `/api/v1/version`     | Yes  | Release, build, and build timestamp |
| GET    | `/api/v1/local-key`   | No   | Local bootstrap key                 |

### Workspaces and records

| Method       | Path                                                   | Purpose                          |
| ------------ | ------------------------------------------------------ | -------------------------------- |
| GET, POST    | `/api/v1/workspaces`                                   | List or create workspaces        |
| GET, DELETE  | `/api/v1/workspaces/{id}`                              | Read or delete a workspace       |
| POST, DELETE | `/api/v1/workspaces/{id}/api-key`                      | Create or revoke a workspace key |
| DELETE       | `/api/v1/workspaces/{id}/memory/episodes/{episode_id}` | Delete an episode                |
| DELETE       | `/api/v1/workspaces/{id}/memory/facts/{fact_id}`       | Delete a fact                    |
| DELETE       | `/api/v1/workspaces/{id}/conversations/{conv_id}`      | Delete a conversation            |

### Providers, subagents, and context

| Method      | Path                               | Purpose                                                                |
| ----------- | ---------------------------------- | ---------------------------------------------------------------------- |
| GET, POST   | `/api/v1/providers`                | List or register model providers                                       |
| GET, DELETE | `/api/v1/providers/{id}`           | Read or remove a provider                                              |
| POST        | `/api/v1/providers/{id}/test`      | Test provider connectivity                                             |
| GET         | `/api/v1/providers/{id}/models`    | List provider models                                                   |
| GET, POST   | `/api/v1/subagents`                | List or create subagent profiles                                       |
| GET         | `/api/v1/subagents/ide-files`      | List generated IDE files                                               |
| GET, PUT    | `/api/v1/subagents/ide-file`       | Read or write a generated IDE file                                     |
| POST        | `/api/v1/context/prepare`          | Prepare a task context pack; JSON body needs `workspace_id` and `task` |
| GET         | `/api/v1/context/orientation/{id}` | Read workspace orientation                                             |
| GET         | `/api/v1/graph/{id}`               | Read graph nodes and edges                                             |

### Backup, memory, embeddings, and operations

| Method | Path                                     | Purpose                                                          |
| ------ | ---------------------------------------- | ---------------------------------------------------------------- |
| POST   | `/api/v1/backup/run`                     | Create an encrypted backup; body needs `workspace_id`            |
| GET    | `/api/v1/backup/{id}/list`               | List backups for a workspace                                     |
| POST   | `/api/v1/backup/{id}/restore`            | Restore latest or requested backup; body may include `backup_id` |
| GET    | `/api/v1/audit`                          | Search audit events                                              |
| GET    | `/api/v1/audit/export`                   | Export audit events; `format=csv` is required                    |
| GET    | `/api/v1/memory/{workspace_id}/episodes` | Search/list memory episodes with `q` and `limit`                 |
| POST   | `/api/v1/memory/{workspace_id}/record`   | Record a memory event                                            |
| POST   | `/api/v1/memory/{workspace_id}/embed`    | Generate missing episode embeddings                              |
| POST   | `/api/v1/embedding/configure`            | Set `provider_id` and `model` for embeddings                     |
| POST   | `/api/v1/ops/index/{id}`                 | Rebuild a workspace index                                        |
| POST   | `/api/v1/ops/graph/{id}`                 | Rebuild a workspace graph                                        |
| GET    | `/api/v1/ops/doctor`                     | Run API-side health checks                                       |
| GET    | `/api/v1/ops/knowledge/audit`            | Audit knowledge data                                             |
| POST   | `/api/v1/ops/knowledge/populate/{id}`    | Populate global knowledge from projects                          |

### Knowledge and tech stack

| Method    | Path                                      | Purpose                                  |
| --------- | ----------------------------------------- | ---------------------------------------- |
| GET, POST | `/api/v1/knowledge`                       | List or create facts                     |
| POST      | `/api/v1/knowledge/import/docs`           | Import documentation from URL or content |
| GET       | `/api/v1/knowledge/sessions`              | List knowledge sessions                  |
| GET       | `/api/v1/knowledge/sessions/{session_id}` | Read session facts                       |
| GET       | `/api/v1/knowledge/dedup/find`            | Find duplicate facts                     |
| POST      | `/api/v1/knowledge/dedup/merge`           | Merge duplicate facts                    |
| GET       | `/api/v1/techstack`                       | Read stored tech stack                   |
| GET, POST | `/api/v1/techstack/{workspace_id}`        | Read or analyze and store a tech stack   |
| POST      | `/api/v1/techstack/{workspace_id}/detect` | Analyze without persisting               |

### Projects, conversations, and skills

| Method | Path                                               | Purpose                                               |
| ------ | -------------------------------------------------- | ----------------------------------------------------- |
| GET    | `/api/v1/projects`                                 | List projects; supports `workspace` query             |
| GET    | `/api/v1/projects/discover`                        | Discover project candidates                           |
| POST   | `/api/v1/projects/confirm`                         | Register selected project candidates                  |
| GET    | `/api/v1/event-memory/{workspace_id}`              | Search event memory                                   |
| GET    | `/api/v1/conversations`                            | List conversations                                    |
| GET    | `/api/v1/conversations/search`                     | Search messages; `workspace` and `query` are required |
| POST   | `/api/v1/conversations/import`                     | Import detected conversation sources                  |
| GET    | `/api/v1/conversations/sources`                    | List detected sources                                 |
| POST   | `/api/v1/conversations/sync-vscode`                | Import VS Code chat sessions                          |
| GET    | `/api/v1/conversations/{conversation_id}/messages` | List conversation messages                            |
| GET    | `/api/v1/skills/{workspace_id}`                    | List workflow skills; supports `status`               |

### Approvals, policy, telemetry, and settings

| Method      | Path                        | Purpose                                           |
| ----------- | --------------------------- | ------------------------------------------------- |
| GET         | `/api/v1/approvals/pending` | List pending agent approvals                      |
| POST        | `/api/v1/approvals/{id}`    | Resolve an approval                               |
| GET, POST   | `/api/v1/policies`          | List or create policies                           |
| PUT, DELETE | `/api/v1/policies/{id}`     | Update or delete a policy                         |
| POST        | `/api/v1/policies/test`     | Evaluate a policy request                         |
| GET         | `/api/v1/telemetry/status`  | Read telemetry state and event count              |
| POST        | `/api/v1/telemetry/config`  | Enable or disable telemetry; body needs `enabled` |
| GET, PUT    | `/api/v1/settings`          | Read or save settings                             |

## Workspace API keys

Create a scoped key and store it immediately; the raw value is returned only once:

```bash
curl -X POST \
  -H "Authorization: Bearer <global-key>" \
  http://127.0.0.1:7747/api/v1/workspaces/my-project/api-key
```

Revoke it with `DELETE` on the same path. Workspace keys are stored as SHA-256 hashes and are accepted by the API authentication middleware.

## Gateway routes are separate

The local AI gateway is not under `/api/v1`. Its default routes are documented in [configuration-reference.md](configuration-reference.md): `/health`, `/v1/models`, `/v1/chat/completions`, `/dashboard`, `/metrics/*`, `/request-log`, `/tool-events`, and `/routing-decisions`.
