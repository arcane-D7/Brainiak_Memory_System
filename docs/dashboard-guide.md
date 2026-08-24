# Dashboard Guide

The dashboard is a React 19 + Vite SPA in `apps/dashboard`. It talks to the Brainiak REST API under `/api/v1`.

## Run it

For development:

```bash
cd apps/dashboard
npm install
npm run dev
```

Vite listens on `http://localhost:4173`. The proxy sends `/api` and gateway paths to `http://127.0.0.1:7747`.

For the desktop-integrated experience:

```bash
brainiak dashboard
```

The Tauri shell embeds the built dashboard and starts the API on `127.0.0.1:7747`. See [the desktop guide](desktop-guide.md).

## Authentication

The browser client requests `/api/v1/local-key` and stores the returned key in local storage. Tauri obtains the same key through the `get_api_key` command. All subsequent protected requests use `Authorization: Bearer <key>`.

When running Vite separately, start the API first:

```bash
brainiak api --addr 127.0.0.1:7747
```

## Navigation

The current navigation contains 20 pages in three sections:

- **Core:** Overview, Workspaces, Model Providers, Subagents.
- **Intelligence:** Context Pack, Memory Browser, Graph, Projects, Conversations, Skills, Event Memory, Knowledge, Tech Stack, Approval Queue.
- **Operations:** Backup, Audit, Security, Policy, Gateway Metrics, Settings.

The source of truth for names and ordering is `apps/dashboard/src/constants/navigation.ts`.

## API groups used by the UI

The dashboard calls workspaces, providers, subagents, context, graph, memory, knowledge, projects, conversations, skills, approvals, policies, telemetry, settings, and gateway metrics. The complete server contract is in [the REST API reference](rest-api-reference.md).

## Build

```bash
cd apps/dashboard
npm run build
npm run test
npx tsc --noEmit
npx biome check src
```

The desktop build runs the dashboard build through `apps/desktop/src-tauri/tauri.conf.json` and `scripts/pre-tauri-build.ps1`.

## Common issues

- `401`: refresh the local key with `GET /api/v1/local-key` or restart the API, then reload the page.
- Connection refused: confirm that `brainiak api` is listening on port `7747`.
- CORS errors: use the configured Vite port `4173` or one of the origins allowed by `brainiak-api`.
- Empty workspace views: create a workspace and run `brainiak index rebuild --workspace <id>` first.
