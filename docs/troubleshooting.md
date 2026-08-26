# Troubleshooting

## First checks

```bash
brainiak doctor
brainiak smoke-test
brainiak release-check
```

For repository development:

```powershell
pwsh -File scripts/health-check.ps1
```

## API problems

### `401 Unauthorized`

Retrieve the current global key with `brainiak api-key` and send it as `Authorization: Bearer <key>`. The dashboard normally refreshes `/api/v1/local-key` automatically. Workspace keys can be created through `POST /api/v1/workspaces/{id}/api-key`.

### Port `7747` is occupied

The API and desktop app use `127.0.0.1:7747` by default. Find the owner and stop it, or start the standalone API with another `--addr`. The desktop shell is fixed to the default API port.

### Dashboard cannot connect

Start the API, then run Vite on port `4173`:

```bash
brainiak api --addr 127.0.0.1:7747
cd apps/dashboard
npm run dev
```

Check that the browser is using `/api/v1` and that the API key bootstrap endpoint responds.

## Index and memory problems

If a search reports a missing index:

```bash
brainiak index rebuild --workspace <id>
```

Use `--full` to ignore the incremental hash cache. Memory search is available without embeddings; configure an embedding provider only when semantic search is needed.

## MCP problems

Start the actual server command:

```bash
brainiak mcp start
```

For HTTP MCP, use `GET /health`, `GET /tools`, and `POST /mcp/rpc`. Set `BRAINIAK_MCP_TOKEN` or pass `--api-key` when authentication is required. There is no `brainiak mcp tools` or `brainiak mcp token generate` command in the current CLI.

If the MCP process reports a primary instance, it enters proxy mode only when both conditions are true: the lock PID belongs to a Brainiak process and `127.0.0.1:7748/health` responds. This prevents Windows PID reuse, such as a stale lock pointing to `chrome.exe`, from causing `primary unreachable`. Proxy instances must inherit the same `BRAINIAK_MCP_TOKEN` as the primary. A stale or mismatched lock is recovered automatically. The recovery path was validated with a lock containing a live Chrome PID: the MCP server took over the lock and completed the stdio `initialize` handshake without proxy mode.

## Gateway problems

```bash
brainiak gateway status
brainiak gateway serve --addr 127.0.0.1:7748 --config brainiak.providers.yaml --policies brainiak.policies.yaml
```

Check `BRAINIAK_GATEWAY_TOKEN`, provider environment variables, and the YAML paths. `--profiles` is accepted but profile loading is not implemented in the current CLI flow.

## Backup and sync problems

- Restore requires the same `~/.brainiak/secrets/backup.key` that encrypted the backup.
- Backup destinations and sync databases are separate features; check the relevant guide.
- For sync, verify the provider URL, `env:NAME` credential, schema output from `brainiak sync schema`, and workspace ID.

## Desktop problems

- Confirm WebView2/Tauri prerequisites on Windows.
- Confirm that the dashboard was built into `apps/dashboard/dist`.
- If the single-instance message appears, close the existing app. Remove a lock only after confirming its PID is not alive.
