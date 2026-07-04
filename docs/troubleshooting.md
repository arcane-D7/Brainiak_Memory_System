# Troubleshooting Guide

*Last updated: 2026-07-04*

A comprehensive guide to diagnosing and resolving common issues with the Brainiak Memory System.

---

## Table of Contents

- [1. Installation Issues](#1-installation-issues)
- [2. API Server Issues](#2-api-server-issues)
- [3. MCP Server Issues](#3-mcp-server-issues)
- [4. Gateway Issues](#4-gateway-issues)
- [5. Indexing Issues](#5-indexing-issues)
- [6. Dashboard Issues](#6-dashboard-issues)
- [7. Desktop Issues](#7-desktop-issues)
- [8. Memory Issues](#8-memory-issues)
- [9. Backup Issues](#9-backup-issues)
- [10. Sync Issues](#10-sync-issues)

---

## 1. Installation Issues

### brainiak: command not found

| Field | Details |
|-------|---------|
| **Symptom** | Running `brainiak` produces `command not found` |
| **Cause** | The binary is not in your `PATH` |
| **Solution** | Use the absolute path (`./target/release/brainiak` or `.\target\release\brainiak.exe`) or add the directory to your `PATH`: Linux/macOS: `export PATH="$PWD/target/release:$PATH"`; Windows: `$env:PATH = "$PWD\target\release;$env:PATH"` |

### cargo build fails

| Field | Details |
|-------|---------|
| **Symptom** | `cargo build --release` fails with compilation errors |
| **Cause** | Missing or outdated Rust toolchain |
| **Solution** | Run `rustup update` to get the latest stable toolchain (minimum 1.85+). Verify with `rustc --version`. If `rustup` is not installed, get it from [rustup.rs](https://rustup.rs). |

### pnpm / npm not found

| Field | Details |
|-------|---------|
| **Symptom** | Running `pnpm install` or `npm install` produces `command not found` |
| **Cause** | Node.js / pnpm is not installed or not in `PATH` |
| **Solution** | Install Node.js 22+ from [nodejs.org](https://nodejs.org). Then install pnpm: `npm install -g pnpm`. Verify with `node --version` and `pnpm --version`. |

### Rust toolchain version too old

| Field | Details |
|-------|---------|
| **Symptom** | Cargo complains about minimum Rust version or uses nightly features incorrectly |
| **Cause** | Installed Rust version is below 1.85 |
| **Solution** | Run `rustup update stable`. If you are on an older `rustup` version, run `rustup self update` first. |

### Git not found

| Field | Details |
|-------|---------|
| **Symptom** | `git` commands fail with `command not found` |
| **Cause** | Git is not installed or not in `PATH` |
| **Solution** | Install Git from [git-scm.com](https://git-scm.com) or via your package manager. Verify with `git --version`. |

### Tauri prerequisites missing (WebView2 on Windows / webkit2gtk on Linux)

| Field | Details |
|-------|---------|
| **Symptom** | Desktop build fails with missing WebView2 or webkit2gtk errors |
| **Cause** | Required system dependencies for Tauri are not installed |
| **Solution** | **Windows**: Install [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) (usually pre-installed on Windows 10+). **Linux**: `sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`. **macOS**: WebView2 is built into Safari — no additional install needed. |

---

## 2. API Server Issues

### Port 7747 already in use

| Field | Details |
|-------|---------|
| **Symptom** | `Address already in use` or `port 7747 already in use` when starting the API |
| **Cause** | Another process is already bound to port 7747 |
| **Solution** | Kill the existing process or configure a different port. To find the process: `netstat -ano | findstr :7747` (Windows), `lsof -i :7747` (Linux/macOS). Kill with `kill <PID>` (Linux/macOS) or `taskkill /PID <PID> /F` (Windows). |

### SQLite database locked

| Field | Details |
|-------|---------|
| **Symptom** | `database is locked` errors in API logs |
| **Cause** | Concurrent write contention on the SQLite database |
| **Solution** | Verify WAL mode is enabled: `PRAGMA journal_mode=WAL;`. Increase `busy_timeout`: `PRAGMA busy_timeout=5000;`. Reduce concurrent write operations if possible. |

### Auth failures (401 Unauthorized)

| Field | Details |
|-------|---------|
| **Symptom** | API returns `401 Unauthorized` for all requests |
| **Cause** | Missing or invalid API key |
| **Solution** | Set the `BRAINIAK_API_KEY` environment variable to match the configured key. If using the dashboard, ensure the API key is configured in Settings. |

### Connection refused

| Field | Details |
|-------|---------|
| **Symptom** | `Connection refused` when trying to reach the API |
| **Cause** | The API server is not running, or the host/port is wrong |
| **Solution** | Start the server with `brainiak api start`. Verify the host and port match your configuration (default: `127.0.0.1:7747`). Check that no firewall is blocking the port. |

### API server won't start

| Field | Details |
|-------|---------|
| **Symptom** | API server crashes immediately or hangs |
| **Cause** | Misconfigured settings.toml or missing data directory |
| **Solution** | Run `brainiak init` to regenerate configuration. Check `~/.config/brainiak/settings.toml` (or `%APPDATA%\brainiak\settings.toml` on Windows) for invalid values. Add `-v` or `--trace` for verbose logs. |

### CORS errors in browser

| Field | Details |
|-------|---------|
| **Symptom** | Browser console shows CORS policy errors when accessing the API |
| **Cause** | The API's `Access-Control-Allow-Origin` header does not include the dashboard origin |
| **Solution** | Ensure the API server is configured with the correct allowed origins. The default dashboard (Vite dev server on port 1420) must match. Set `allowed_origins` in `settings.toml`. |

### API returns empty responses

| Field | Details |
|-------|---------|
| **Symptom** | API endpoints return `200 OK` with an empty body |
| **Cause** | Database is empty or queries return no rows |
| **Solution** | Check that the workspace has indexed data: `brainiak index rebuild`. Verify the database file exists and is not corrupt. Run a test query: `brainiak search "test"`. |

### Request body too large

| Field | Details |
|-------|---------|
| **Symptom** | API returns `413 Payload Too Large` |
| **Cause** | The request body exceeds the configured size limit |
| **Solution** | Reduce the payload size or increase `max_body_size` in `settings.toml`. For sync operations, reduce batch sizes. The default free-tier limit is 10 MB; pro is 100 MB. |

---

## 3. MCP Server Issues

### stdio transport not working

| Field | Details |
|-------|---------|
| **Symptom** | IDE reports MCP connection failure or timeout |
| **Cause** | The stdio MCP server is not running or not properly configured |
| **Solution** | Start the server manually with `brainiak mcp start` in a terminal. Verify the IDE configuration points to the correct command and arguments. For VS Code, check `.vscode/mcp.json` has the correct entry. |

### HTTP backend auth failure

| Field | Details |
|-------|---------|
| **Symptom** | `401 Unauthorized` from MCP HTTP backend |
| **Cause** | Missing or incorrect `BRAINIAK_MCP_TOKEN` environment variable |
| **Solution** | Set the `BRAINIAK_MCP_TOKEN` environment variable to match the backend's expected token. Regenerate if needed: `brainiak mcp token generate`. |

### Tool not found

| Field | Details |
|-------|---------|
| **Symptom** | MCP client reports `tool not found` when calling a Brainiak tool |
| **Cause** | The tool has not been registered or the MCP server is not fully initialized |
| **Solution** | Verify the server is running: `brainiak mcp start`. List available tools: `brainiak mcp tools`. Ensure the MCP manifest includes the tool. Restart the server if tools were recently added. |

### Path traversal blocked

| Field | Details |
|-------|---------|
| **Symptom** | MCP tool returns a security error when accessing files |
| **Cause** | The workspace_id or path validation prevents access to the requested path |
| **Solution** | Ensure the requested path is within the workspace boundaries. Check `workspace_id` in the request. Verify the workspace's root path is configured correctly in `brainiak workspace list`. |

### MCP connection refused

| Field | Details |
|-------|---------|
| **Symptom** | IDE shows `MCP connection refused` |
| **Cause** | MCP server not running or wrong transport configured |
| **Solution** | Start the server with `brainiak mcp start`. If using HTTP transport, verify the port matches. If using stdio, ensure the binary path is correct. |

### Profile not found after install

| Field | Details |
|-------|---------|
| **Symptom** | Subagent profile is not recognized after `brainiak subagent install` |
| **Cause** | Wrong provider or config file path |
| **Solution** | Run `brainiak subagent list` to confirm the provider. Re-run install with the correct `--provider` flag. Verify the config file exists at the expected location for your IDE. |

---

## 4. Gateway Issues

### Provider returns 401 Unauthorized

| Field | Details |
|-------|---------|
| **Symptom** | API calls routed through the gateway fail with `401` from the provider |
| **Cause** | Invalid or expired API key for the LLM provider (OpenAI, Anthropic, etc.) |
| **Solution** | Check the API key for the provider: `brainiak model list`. Update with `brainiak model add <provider> --api-key <new-key>`. Verify the key has not expired in the provider's dashboard. |

### Request timeout

| Field | Details |
|-------|---------|
| **Symptom** | Gateway requests hang and eventually time out |
| **Cause** | The upstream provider is slow, or the timeout configuration is too low |
| **Solution** | Increase the timeout value in the provider configuration. For long-running LLM tasks, consider using streaming. Check provider status page for outages. |

### Rate limit exceeded

| Field | Details |
|-------|---------|
| **Symptom** | Gateway returns `429 Too Many Requests` |
| **Cause** | Request frequency exceeds the provider's rate limit |
| **Solution** | Reduce request frequency. Implement exponential backoff in your client. Check your plan's rate limits on the provider's dashboard. If using OpenAI, consider a higher usage tier. |

### Model not found

| Field | Details |
|-------|---------|
| **Symptom** | `Model not found` error when routing through the gateway |
| **Cause** | The model alias does not match a configured model |
| **Solution** | Check configured models: `brainiak model list`. Verify the model alias is correct. Add the model: `brainiak model add <provider> --model <model-name>`. |

### Provider test fails

| Field | Details |
|-------|---------|
| **Symptom** | Provider connectivity test in the dashboard fails |
| **Cause** | Wrong base URL, missing API key, or network issue |
| **Solution** | Verify the base URL and API key environment variable. Check network connectivity to the provider's endpoint. Ensure no firewall or VPN is blocking the connection. |

---

## 5. Indexing Issues

### Slow indexing

| Field | Details |
|-------|---------|
| **Symptom** | `brainiak index rebuild` takes excessively long |
| **Cause** | Single-threaded processing for a large repository |
| **Solution** | Enable rayon parallelism by setting `RAYON_NUM_THREADS` (defaults to number of CPU cores). For very large repos, narrow the scope with `--include` patterns or run on a subset of files. |

### Missing files in index

| Field | Details |
|-------|---------|
| **Symptom** | Some files are not found by search after indexing |
| **Cause** | Files are excluded by `.brainiakignore` patterns or unsupported file types |
| **Solution** | Check `.brainiakignore` in the repository root for exclusion patterns. Verify the file extension is in the supported list. Run with `--verbose` to see which files were skipped and why. |

### Out of memory during indexing

| Field | Details |
|-------|---------|
| **Symptom** | Indexing crashes with an out-of-memory error |
| **Cause** | Batch size is too large for available RAM |
| **Solution** | Reduce the batch size: `brainiak index rebuild --batch-size 100` (default is typically higher). Close other memory-intensive applications. On low-memory systems, add swap space. |

### SHA-256 mismatch

| Field | Details |
|-------|---------|
| **Symptom** | Index verification reports SHA-256 hash mismatches |
| **Cause** | File encoding changed (e.g., CRLF to LF) or file was modified after indexing |
| **Solution** | Rebuild the index: `brainiak index rebuild`. Ensure consistent line endings via `.gitattributes` (e.g., `* text=auto`). Avoid modifying files during indexing. |

### Empty search results

| Field | Details |
|-------|---------|
| **Symptom** | `brainiak search` returns no results |
| **Cause** | Index has not been built yet or is out of date |
| **Solution** | Run `brainiak index rebuild` to build the index. Verify the workspace is active with `brainiak workspace list`. Ensure the search query matches indexed content. |

---

## 6. Dashboard Issues

### Blank page on load

| Field | Details |
|-------|---------|
| **Symptom** | Dashboard opens but shows a white/blank screen |
| **Cause** | The API server is not running, or the dashboard cannot reach it |
| **Solution** | Start the API server with `brainiak api start`. Open the browser console (F12) and check for network errors. Verify the API URL in the dashboard settings matches the running server. |

### API connection failed indicator

| Field | Details |
|-------|---------|
| **Symptom** | The API key indicator in the dashboard is red |
| **Cause** | No API key configured in the dashboard settings |
| **Solution** | Set the API key in the dashboard Settings page or via the `BRAINIAK_API_KEY` environment variable before starting. |

### Port 1420 in use

| Field | Details |
|-------|---------|
| **Symptom** | Dashboard fails to start with `port 1420 in use` |
| **Cause** | Another dashboard instance is already running on that port |
| **Solution** | Kill the existing process or configure a different port in `vite.config.ts`. To find the process: `netstat -ano | findstr :1420` (Windows), `lsof -i :1420` (Linux/macOS). |

### Cannot find module errors

| Field | Details |
|-------|---------|
| **Symptom** | `Error: Cannot find module` when building or starting the dashboard |
| **Cause** | Node dependencies are not installed |
| **Solution** | Run `npm install` (or `pnpm install`) in `apps/dashboard/`. If the error persists, delete `node_modules` and `package-lock.json` and reinstall. |

### Build errors (TypeScript)

| Field | Details |
|-------|---------|
| **Symptom** | `npx tsc --noEmit` reports type errors |
| **Cause** | TypeScript type violations in the dashboard code |
| **Solution** | Run `npx tsc --noEmit` to see the specific errors. Fix type annotations or imports as needed. Run `npx biome check` for lint and formatting issues. |

### Test failures

| Field | Details |
|-------|---------|
| **Symptom** | `npx vitest run` reports failing tests |
| **Cause** | Code changes introduced breaking changes, or test environment differs |
| **Solution** | Run `npx vitest run` to see detailed failure output. Check the test file for expected values and mock data. Ensure all API mocks are up to date with the current API contract. |

### Pages are slow to load

| Field | Details |
|-------|---------|
| **Symptom** | Dashboard pages load slowly, especially after a fresh build |
| **Cause** | Lazy loading loads components on first request rather than pre-loading |
| **Solution** | This is expected behavior. Subsequent navigation to the same pages is faster. For production builds, assets are cached by the browser. |

### Knowledge graph doesn't appear

| Field | Details |
|-------|---------|
| **Symptom** | The knowledge graph visualization shows an empty canvas |
| **Cause** | The graph data has not been generated yet |
| **Solution** | Navigate to the Overview page and click *Rebuild Graph*. If it still does not appear, verify the workspace index is built first. |

### Backup fails from dashboard

| Field | Details |
|-------|---------|
| **Symptom** | Backup operation in the dashboard fails with a generic error |
| **Cause** | Insufficient disk space or workspace misconfigured |
| **Solution** | Check available disk space. Ensure the workspace has a valid root path configured. Check the Dashboard's Terminal Panel for detailed error messages. |

---

## 7. Desktop Issues

### WebView2 missing (Windows)

| Field | Details |
|-------|---------|
| **Symptom** | Desktop app fails to start with a WebView2 error on Windows |
| **Cause** | WebView2 runtime is not installed |
| **Solution** | Install the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (Evergreen). On Windows 10 and newer, it is typically pre-installed. Restart the application after installation. |

### Port conflict

| Field | Details |
|-------|---------|
| **Symptom** | Desktop app cannot bind to the configured port |
| **Cause** | Another application is using the same port |
| **Solution** | Change the port in the desktop app settings or `settings.toml`. Kill the conflicting process if possible. |

### Desktop app won't start

| Field | Details |
|-------|---------|
| **Symptom** | The desktop app exits immediately or shows no window |
| **Cause** | Configuration issue, missing dependencies, or runtime error |
| **Solution** | Check logs in `~/.brainiak/logs/` (or `%APPDATA%\brainiak\logs\` on Windows). Run the binary from a terminal to see stderr output. Verify `settings.toml` has valid values. Try running `brainiak api start` separately to isolate the issue. |

### Tray icon not showing

| Field | Details |
|-------|---------|
| **Symptom** | The system tray icon does not appear after starting the desktop app |
| **Cause** | System tray settings or platform limitations |
| **Solution** | Check your system tray settings (hidden icons). On Linux, ensure `libayatana-appindicator3-dev` is installed. Restart the app. Some desktop environments (e.g., Wayland) may require additional configuration. |

### Build fails on Linux (webkit2gtk)

| Field | Details |
|-------|---------|
| **Symptom** | `cargo build -p brainiak-desktop` fails on Linux with webkit2gtk errors |
| **Cause** | Missing Tauri system dependencies |
| **Solution** | Install dependencies: `sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libssl-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev`. For Fedora: `sudo dnf install webkit2gtk4.1-devel` (see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)). |

---

## 8. Memory Issues

### Vector search returns no results

| Field | Details |
|-------|---------|
| **Symptom** | Semantic/vector-based search returns empty results |
| **Cause** | Embedding dimension mismatch or vectors not computed |
| **Solution** | Ensure the embedding model dimension matches the index configuration. Rebuild the vector index: `brainiak index rebuild`. Verify that memory events have embeddings by checking the database. |

### HNSW build fails

| Field | Details |
|-------|---------|
| **Symptom** | HNSW (Hierarchical Navigable Small World) index construction fails |
| **Cause** | Invalid vector format, zero-length vectors, or incompatible dimension |
| **Solution** | Check vector dimensions match between the embedding model and the HNSW configuration. Remove any zero-length or all-zero vectors. Rebuild from scratch: `brainiak index rebuild`. |

### Embeddings all zeros

| Field | Details |
|-------|---------|
| **Symptom** | Searched memory returns garbage results or the embeddings are all zeros |
| **Cause** | The embedding function failed silently or returned degenerate vectors |
| **Solution** | Verify the embedding provider is configured correctly. Test the embedding function directly: `brainiak memory embed --text "test"`. Check logs for embedding provider errors. Reset and recompute: `brainiak index rebuild --force`. |

### Memory event not found

| Field | Details |
|-------|---------|
| **Symptom** | A previously recorded memory event cannot be retrieved |
| **Cause** | Wrong workspace or the event was stored under a different scope |
| **Solution** | Verify the active workspace: `brainiak workspace list`. Check `brainiak memory list` to see recent events. Search with a broader query. Events may be in a different workspace — switch workspaces and retry. |

### Embedding provider unreachable

| Field | Details |
|-------|---------|
| **Symptom** | Memory operations fail with connection timeout to the embedding service |
| **Cause** | The embedding provider's API endpoint is unreachable or misconfigured |
| **Solution** | Check network connectivity to the embedding provider. Verify the endpoint URL in `settings.toml`. If using a local embedding model, ensure it is running and the port is correct. |

### Duplicate memory events

| Field | Details |
|-------|---------|
| **Symptom** | The same memory event appears multiple times in search results |
| **Cause** | Deduplication logic was bypassed or the same event was recorded across syncs |
| **Solution** | Run `brainiak memory deduplicate` to merge duplicate entries. Check sync configuration for duplicate pushes. Avoid recording the same event from multiple sources. |

---

## 9. Backup Issues

### Device key mismatch

| Field | Details |
|-------|---------|
| **Symptom** | `Device key mismatch` error when restoring a backup |
| **Cause** | Restoring on a different machine or using a different master password |
| **Solution** | Use the same master password that was used to create the backup. If the device key differs, copy the key file from the original machine or set the same secret environment variable that was used during backup. |

### Manifest hash mismatch

| Field | Details |
|-------|---------|
| **Symptom** | `Manifest hash mismatch` error during backup verification |
| **Cause** | File corruption during backup creation or storage |
| **Solution** | Re-run `brainiak backup run` to create a fresh backup. Verify integrity with `brainiak backup test`. If the issue persists, check disk health and storage medium reliability. |

### Backup too large

| Field | Details |
|-------|---------|
| **Symptom** | Backup archive is unexpectedly large |
| **Cause** | Build artifacts, logs, or other excluded files were included |
| **Solution** | Re-run with default exclusions. Add `.brainiakignore` patterns for large directories. Use `brainiak backup test` (dry-run) to preview the file list before creating the archive. Manually exclude directories with `--exclude` flags. |

### Sync push failed

| Field | Details |
|-------|---------|
| **Symptom** | `brainiak sync push` fails after backup |
| **Cause** | Missing cloud credentials or incorrect bucket permissions |
| **Solution** | Run `brainiak sync setup` again to reconfigure provider credentials. Verify the bucket exists and permissions are correct. Check network connectivity to the cloud provider. |

### Restore overwrites current data

| Field | Details |
|-------|---------|
| **Symptom** | Restore operation warns about overwriting existing data |
| **Cause** | No `--output` flag was specified |
| **Solution** | Always use `--output <path>` for a non-destructive restore to a separate directory. Alternatively, back up the current state first with `brainiak backup run` before restoring in-place. |

### Backup list is empty

| Field | Details |
|-------|---------|
| **Symptom** | `brainiak backup list` shows no backups |
| **Cause** | No backups have been created, or the backup directory path is wrong |
| **Solution** | Run `brainiak backup setup` to confirm the backup directory path. Create a backup with `brainiak backup run`. Verify the configured path exists and is writable. |

---

## 10. Sync Issues

### Provider auth failed

| Field | Details |
|-------|---------|
| **Symptom** | Sync push/pull returns `401 Unauthorized` for the provider |
| **Cause** | Invalid or expired credentials for the sync provider |
| **Solution** | Check the relevant environment variable for your provider (e.g., `SUPABASE_SERVICE_ROLE_KEY`, `NEON_DATABASE_URL`). Regenerate credentials in the provider's dashboard. Update the configuration: `brainiak sync setup --provider <provider>`. |

### 404 Not Found — wrong URL

| Field | Details |
|-------|---------|
| **Symptom** | Sync returns `404 Not Found` |
| **Cause** | The project URL or database endpoint is incorrect |
| **Solution** | Verify the URL matches the provider's dashboard. For Supabase: Project Settings → API. For Turso: `turso db show`. For Neon: Connection Details → HTTP endpoint. For PlanetScale: database HTTP URL. For MongoDB Atlas: Data API URL. |

### Schema not created

| Field | Details |
|-------|---------|
| **Symptom** | Sync fails with `relation "brainiak_episodes" does not exist` or similar |
| **Cause** | The required database schema has not been created |
| **Solution** | Run the schema SQL for your provider. For Supabase/Neon: use the SQL Editor. For Turso: `turso db shell <database> < schema.sql`. For PlanetScale: use the branch's console. For MongoDB: collections are created automatically on first write. |

### RLS policy blocks writes

| Field | Details |
|-------|---------|
| **Symptom** | `P0001: new row violates row-level security` |
| **Cause** | Supabase Row-Level Security policies block write operations |
| **Solution** | Disable RLS on the relevant tables, or configure proper policies that permit writes from the service role. This applies only to Supabase. |

### Conflicts during sync

| Field | Details |
|-------|---------|
| **Symptom** | Sync reports conflicts or data divergence |
| **Cause** | The same record was modified in both local and remote stores |
| **Solution** | Check the configured `conflict_strategy` in `SyncConfig`. Options: `last_write_wins` (default — safest), `local_wins`, `remote_wins`. Choose based on which source is authoritative for your use case. |

### Rate limits exceeded

| Field | Details |
|-------|---------|
| **Symptom** | Sync push/pull fails with `429 Too Many Requests` or timeout errors |
| **Cause** | Request frequency exceeds the provider's rate limit |
| **Solution** | Reduce sync frequency. Increase the interval between sync operations. For large datasets, batch operations to stay within per-request limits. Check your provider's plan for rate limit tiers. |

### Unknown sync provider

| Field | Details |
|-------|---------|
| **Symptom** | `unknown sync provider: '...'` error |
| **Cause** | Provider name is misspelled or not supported |
| **Solution** | Use one of the supported providers: `supabase`, `turso`, `libsql`, `neon`, `planetscale`, `mongo_atlas`, `mongodb`. Check the spelling — provider names are case-sensitive. |

### Sync not configured for workspace

| Field | Details |
|-------|---------|
| **Symptom** | `sync not configured for workspace` error |
| **Cause** | Sync has not been set up for the active workspace |
| **Solution** | Run `brainiak sync setup --workspace <name> --provider <provider>` to configure sync for the workspace. Verify the workspace exists with `brainiak workspace list`. |

### Push succeeds but nothing appears remotely

| Field | Details |
|-------|---------|
| **Symptom** | Sync push completes without errors, but no data appears in the remote database |
| **Cause** | Wrong workspace ID in the sync configuration |
| **Solution** | Check that `workspace_id` in the sync config matches the ID used during push. Verify with `brainiak sync status --workspace <name>`. Perform a full pull without `--since` to verify data round-trips correctly. |

### Pull returns no data

| Field | Details |
|-------|---------|
| **Symptom** | Sync pull returns zero records |
| **Cause** | No data was created since the `--since` timestamp, or the workspace ID mismatch |
| **Solution** | Do a full pull by omitting `--since`. Verify the workspace ID matches. Check that data exists in the remote database using the provider's dashboard or CLI. |

### Data counts lower than expected

| Field | Details |
|-------|---------|
| **Symptom** | After push/pull, statistics show fewer items than expected |
| **Cause** | Empty payload items are skipped; duplicates are merged |
| **Solution** | Only non-empty payload items are transmitted. Duplicate primary keys are merged. Check that all expected items have non-empty content. Verify the counts match the provider's actual row counts. |

### Env var not set

| Field | Details |
|-------|---------|
| **Symptom** | Sync fails with `env var '...' not set` |
| **Cause** | Required environment variable for the provider is missing |
| **Solution** | Set the required environment variable or use the `keychain:` scheme to store credentials securely. See `docs/sync-guide.md` for the required variables per provider. |

### Pipeline request too large

| Field | Details |
|-------|---------|
| **Symptom** | Turso pipeline fails with `413` |
| **Cause** | The batch of operations exceeds the maximum pipeline request size |
| **Solution** | Reduce the batch size by syncing fewer rows per operation. Split large syncs into smaller batches. |

---

## Getting More Help

- Run any command with `-v` or `--trace` for verbose debug output.
- Check the **Audit** page in the Dashboard for error events.
- Review log files in `~/.brainiak/logs/` (or `%APPDATA%\brainiak\logs\` on Windows).
- Run the **Doctor** diagnostic from the Dashboard's Overview or Audit page.
- Consult the reference documentation in `docs/` for architecture and API details.
- Run `brainiak --help` or `brainiak <subcommand> --help` for built-in CLI help.