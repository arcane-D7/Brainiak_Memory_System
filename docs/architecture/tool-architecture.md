# Tool Architecture

Brainiak has two independent tool surfaces.

```mermaid
flowchart LR
    IDE["IDE or MCP client"] --> MCP["brainiak-mcp\nJSON-RPC tools"]
    Model["OpenAI-compatible client"] --> Gateway["brainiak-gateway\nproxy and policy pipeline"]
    MCP --> Storage["SQLite and workspace index"]
    Gateway --> Storage
    Gateway --> Providers["Configured model providers"]
```

## MCP registry

The MCP registry in `crates/brainiak-mcp/src/registry.rs` stores handlers and metadata together. `build_registry()` in `crates/brainiak-mcp/src/lib.rs` is the single binding point.

- `register()` wraps asynchronous handlers.
- `register_sync()` runs blocking handlers through `spawn_blocking`.
- `meta()` publishes a tool.
- `meta_internal()` registers a callable internal handler that is excluded from `tools/list`.
- `manifest()` emits the public schemas.
- `dispatch_batch()` caps parallel batches at 10 calls.

The current registry snapshot is 34 handlers: 25 public and 9 internal. See [MCP tools](../mcp-tools.md) for the current list.

## Gateway surface

The gateway in `crates/brainiak-gateway` is an OpenAI-compatible proxy. Its route surface is separate from MCP:

- `GET /health`
- `GET /v1/models`
- `POST /v1/chat/completions`
- `GET /dashboard`
- `GET /metrics/models`
- `GET /metrics/providers`
- `GET /metrics/redactions`
- `GET /metrics/conversations`
- `GET /metrics/context`
- `GET /metrics/errors`
- `GET /request-log`
- `GET /tool-events`
- `GET /routing-decisions`

The gateway can load provider aliases from YAML, route through its provider pipeline, sanitize OpenAI responses, stream SSE responses, record local telemetry, and apply secret/policy controls. The default address is `127.0.0.1:7748`; `BRAINIAK_GATEWAY_TOKEN` enables Bearer authentication.

## Shared boundaries

Both surfaces use workspace-scoped data and local SQLite state, but they have different protocols and authentication settings. The REST management API at `127.0.0.1:7747` is documented separately in [the REST reference](../rest-api-reference.md).
