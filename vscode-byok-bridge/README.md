# VS Code BYOK Bridge

> ⚠️ **WARNING: DO NOT USE**
>
> This BYOK (Bring Your Own Key) bridge is currently **blocked** and should not be used.
> It has known issues that prevent it from working correctly.
>
> Use the standard MCP server or gateway instead.

## Status

**BLOCKED** — This component is not functional and is kept for reference only.

## Why It's Blocked

The BYOK bridge has fundamental architecture issues that prevent it from working:
- Proxy double-send issue (fixed in the MCP server, but not in this bridge)
- Authentication flow incompatibility
- Missing error handling

## Alternatives

Instead of the BYOK bridge, use:
1. **MCP Server** — `brainiak-mcp` crate, connects via JSON-RPC
2. **Gateway** — `brainiak-gateway` crate, OpenAI-compatible API
3. **Terminal** — `brainiak-terminal` binary, standalone shell wrapper

## When Will It Be Fixed?

There are no current plans to fix the BYOK bridge. The MCP server and gateway provide
all the necessary functionality. If you need BYOK functionality, use the gateway with
your own API keys configured in `brainiak.providers.yaml`.

---

## Original Documentation (Archived)

# BYOK Bridge for Copilot

Routes the parts of GitHub Copilot that *can* be intercepted to your own
**BYOK (OpenAI-compatible)** API, and exposes a configuration view in the
Activity Bar.

> This extension uses VS Code's **public** provider APIs. It does **not** patch,
> crack, or proxy the Copilot binary, and does not bypass GitHub authentication.

## What it can and cannot replace

| Copilot surface | BYOK substitution | Mechanism |
| --- | --- | --- |
| Chat / Edits / Agent | ✅ Full | `lm.registerLanguageModelChatProvider` (proposed `chatProvider`) — your models appear in the model picker |
| Inline completions (ghost text) | ✅ Full | `registerInlineCompletionItemProvider` (stable). Disable Copilot's own inline completions to avoid duplicates |
| Embeddings (your own tooling) | ⚠️ Partial | A BYOK embeddings provider is registered, but Copilot's `@workspace` index keeps using GitHub embeddings |
| Next Edit Suggestions (NES) | ❌ Not possible | Copilot-internal engine, no public substitution API |
| Auto model selection, token/auth, content-exclusion, server instructions | ❌ Not possible | Enforced server-side by GitHub |

So **Chat, Edits, Agent and inline completions are fully BYOK**; NES and the
Copilot `@workspace` embedding index remain native by design.

## Why a proposed API is required

`registerLanguageModelChatProvider` is behind the **proposed** `chatProvider`
API. Installed extensions can only use proposed APIs when VS Code is launched
with the flag for this extension id.

## Develop / run

```powershell
cd vscode-byok-bridge
npm install
npm run build
# Press F5  (launch config already passes --enable-proposed-api)
```

## Use as an installed extension

```powershell
npm run build
npx @vscode/vsce package
code-insiders --install-extension byok-copilot-bridge-0.1.0.vsix
# Launch Insiders with proposed API enabled for this extension:
code-insiders --enable-proposed-api brainiak.byok-copilot-bridge
```

To make it permanent, add the id to `argv.json`
(`Preferences: Configure Runtime Arguments`):

```json
{ "enable-proposed-api": ["brainiak.byok-copilot-bridge"] }
```

## Configure

Open the **BYOK Bridge** view in the Activity Bar (or run
`BYOK Bridge: Open Configuration`) and set:

- **Endpoint** — base URL of your OpenAI-compatible API (e.g. `https://openrouter.ai/api/v1`).
- **API Key** — stored in VS Code SecretStorage (never in settings.json).
- **Chat Models** — JSON array:
  ```json
  [
    { "id": "deepseek/deepseek-chat", "name": "DeepSeek V3 (BYOK)", "maxInputTokens": 128000, "maxOutputTokens": 8192, "toolCalling": true }
  ]
  ```
- **Inline Completions** — enable + pick a model id.
- **Embeddings** — optional, for your own tooling.

Then open Copilot Chat, click the model picker, and select a **BYOK Bridge** model.

## Settings reference

All settings live under `byokBridge.*` — see the Settings UI (search "BYOK Bridge").
