/**
 * Brainiak VS Code extension (S79-003 + S79-004).
 *
 * Two integration modes over the Brainiak REST API:
 * 1. LM Tools (`vscode.lm.registerTool`) — Brainiak memory/context tools
 *    callable from Copilot's own agent mode.
 * 2. `@brainiak` chat participant — starts a harness session and streams
 *    loop events into Copilot Chat.
 */

import * as vscode from "vscode";
import { registerBrainiakChatSessions } from "./chatSessions";

// ---------------------------------------------------------------------------
// API client
// ---------------------------------------------------------------------------

class BrainiakClient {
  private endpoint: string;
  /** Session-only — never persisted to disk (audit F3). */
  private apiKey: string | undefined;

  constructor() {
    this.endpoint = vscode.workspace
      .getConfiguration("brainiak")
      .get<string>("endpoint", "http://127.0.0.1:7747");
  }

  private async key(): Promise<string> {
    if (this.apiKey) return this.apiKey;
    // Audit F3: the configured setting is the only persisted source; the
    // loopback local-key fallback is restricted to 127.0.0.1/localhost so
    // a remote endpoint cannot silently proxy the local key.
    const configured = vscode.workspace
      .getConfiguration("brainiak")
      .get<string>("apiKey");
    if (configured) {
      this.apiKey = configured;
    } else if (this.isLoopback()) {
      this.apiKey = await this.fetchLocalKey();
    }
    return this.apiKey ?? "";
  }

  /** True when the endpoint targets the local machine only. */
  private isLoopback(): boolean {
    try {
      const url = new URL(this.endpoint);
      return ["127.0.0.1", "localhost", "[::1]", "::1"].includes(url.hostname);
    } catch {
      return false;
    }
  }

  /** Served to loopback origins so the dashboard can bootstrap (S76 auth). */
  private async fetchLocalKey(): Promise<string | undefined> {
    try {
      const res = await fetch(`${this.endpoint}/api/v1/local-key`);
      if (!res.ok) return undefined;
      const body = (await res.json()) as { key?: string };
      return body.key;
    } catch {
      return undefined;
    }
  }

  async get(path: string): Promise<unknown> {
    const key = await this.key();
    const res = await fetch(`${this.endpoint}${path}`, {
      headers: key ? { Authorization: `Bearer ${key}` } : {},
    });
    if (!res.ok) throw new Error(`brainiak api ${path}: ${res.status}`);
    return res.json();
  }

  async post(path: string, body: unknown): Promise<unknown> {
    const key = await this.key();
    const res = await fetch(`${this.endpoint}${path}`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...(key ? { Authorization: `Bearer ${key}` } : {}),
      },
      body: JSON.stringify(body ?? {}),
    });
    if (!res.ok) throw new Error(`brainiak api ${path}: ${res.status}`);
    return res.json();
  }

  async health(): Promise<boolean> {
    try {
      const res = await fetch(`${this.endpoint}/api/v1/health`);
      return res.ok;
    } catch {
      return false;
    }
  }
}

// ---------------------------------------------------------------------------
// LM Tools (S79-003) — Brainiak tools inside Copilot agent mode
// ---------------------------------------------------------------------------

interface ToolResultPayload {
  content: { type: "text"; text: string }[];
}

function toResult(data: unknown): vscode.LanguageModelToolResult {
  const text = typeof data === "string" ? data : JSON.stringify(data, null, 2);
  return new vscode.LanguageModelToolResult([new vscode.LanguageModelTextPart(text)]);
}

function toPayload(text: string): ToolResultPayload {
  return { content: [{ type: "text", text }] };
}

function registerBrainiakTools(client: BrainiakClient): vscode.Disposable[] {
  const disposables: vscode.Disposable[] = [];

  disposables.push(
    vscode.lm.registerTool("brainiak_search_memory", {
      async prepareInvocation() {
        return { invocationMessage: "Searching Brainiak workspace memory" };
      },
      async invoke(options) {
        const query = String(
          (options.input as { query?: string }).query ?? "",
        );
        const data = await client.get(
          `/api/v1/memory/search?q=${encodeURIComponent(query)}`,
        );
        return toResult(data);
      },
    }),
  );

  disposables.push(
    vscode.lm.registerTool("brainiak_get_context_pack", {
      async prepareInvocation(options) {
        return {
          invocationMessage: "Preparing Brainiak context pack (may be slow on first index)",
          confirmationMessages: {
            title: "Brainiak context pack",
            message: new vscode.MarkdownString(
              `Generate a token-budgeted context pack for: **${String(
                (options.input as { task?: string }).task ?? "",
              )}**?`,
            ),
          },
        };
      },
      async invoke(options) {
        const task = String((options.input as { task?: string }).task ?? "");
        const data = await client.post("/api/v1/context-pack", { task });
        return toResult(data);
      },
    }),
  );

  disposables.push(
    vscode.lm.registerTool("brainiak_search_skills", {
      async prepareInvocation() {
        return { invocationMessage: "Searching Brainiak skill library" };
      },
      async invoke(options) {
        const task = String((options.input as { task?: string }).task ?? "");
        const data = await client.get(
          `/api/v1/skills/search?q=${encodeURIComponent(task)}`,
        );
        return toResult(data);
      },
    }),
  );

  return disposables;
}

// ---------------------------------------------------------------------------
// Chat participant (S79-004) — full harness in Copilot Chat
// ---------------------------------------------------------------------------

function eventToMarkdown(e: HarnessEvent): string | undefined {
  switch (e.event) {
    case "tool_call_started":
      return `⚙️ \`${e.tool}\` started…`;
    case "tool_call_finished":
      return e.status === "success"
        ? `✅ \`${e.tool}\` (${e.duration_ms}ms)`
        : `❌ \`${e.tool}\` — ${e.status}`;
    case "thinking":
      return `🧠 effort: ${e.effort ?? "auto"}${e.rationale ? ` — ${e.rationale}` : ""}`;
    case "compaction_applied":
      return `🗜️ compacted ${e.messages_compacted} messages (saved ~${e.tokens_saved} tokens)`;
    case "error":
      return `⚠️ ${e.message}`;
    default:
      return undefined;
  }
}

interface HarnessEvent {
  event: string;
  tool?: string;
  status?: string;
  duration_ms?: number;
  effort?: string;
  rationale?: string;
  messages_compacted?: number;
  tokens_saved?: number;
  message?: string;
  summary?: string;
  session_id?: string;
}

const harnessParticipant: vscode.ChatRequestHandler = async (
  request,
  _context,
  response,
  _token,
) => {
  const client = new BrainiakClient();

  // Slash commands.
  if (request.command === "sessions") {
    const data = (await client.get("/api/v1/harness/sessions")) as {
      sessions?: { session_id: string; status: string; task: string }[];
    };
    response.markdown(
      (data.sessions ?? [])
        .map((s) => `- \`${s.session_id}\` [${s.status}] ${s.task}`)
        .join("\n") || "No harness sessions yet.",
    );
    return;
  }
  if (request.command === "effort") {
    response.markdown(
      "Effort override is sent with the next task. Usage: `@brainiak /effort high <task>`",
    );
    return;
  }

  if (!(await client.health())) {
    response.markdown(
      "⚠️ **Brainiak server is offline.** Start it with:\n\n```bash\nbrainiak api\n```\n\nThen retry `@brainiak <task>`.",
    );
    return;
  }

  // Start a harness session (REST) and stream events.
  const task = request.prompt;
  response.progress("Starting Brainiak harness session…");
  try {
    const started = (await client.post("/api/v1/harness/run", {
      task,
      json: true,
    })) as {
      session_id?: string;
      events?: HarnessEvent[];
      summary?: string;
      status?: string;
    };

    for (const e of started.events ?? []) {
      const line = eventToMarkdown(e);
      if (line) response.markdown(line + "\n\n");
    }
    response.markdown(
      `\n**${started.status ?? "completed"}** — ${started.summary ?? ""}`,
    );

    response.markdown("\n---\n*Follow-ups: resume last session · show failure lessons · `/effort high`*");
    if (started.session_id) {
      response.reference(vscode.Uri.parse(`brainiak-session://${started.session_id}`));
    }
  } catch (err) {
    response.markdown(`⚠️ harness error: ${String(err)}`);
  }
};

// ---------------------------------------------------------------------------
// Activation
// ---------------------------------------------------------------------------

export function activate(context: vscode.ExtensionContext): void {
  const client = new BrainiakClient();

  // LM Tools mode (guarded: the API requires VS Code ≥ 1.90 with LM enabled).
  if (typeof vscode.lm?.registerTool === "function") {
    context.subscriptions.push(...registerBrainiakTools(client));
  }

  // Chat session picker mode (proposed API — registers alongside Local/
  // Copilot CLI/Claude when the VS Code build supports it).
  registerBrainiakChatSessions(context);

  // @brainiak participant.
  const participant = vscode.chat.createChatParticipant(
    "brainiak.harness",
    harnessParticipant,
  );
  participant.iconPath = vscode.Uri.joinPath(
    context.extensionUri,
    "media",
    "icon.svg",
  );
  context.subscriptions.push(participant);

  context.subscriptions.push(
    vscode.commands.registerCommand("brainiak.status", async () => {
      const ok = await client.health();
      vscode.window.showInformationMessage(
        ok ? "Brainiak server: online" : "Brainiak server: offline (run `brainiak api`)",
      );
    }),
  );
}

export function deactivate(): void {
  // nothing to clean up — subscriptions are disposed by VS Code
}

export { toPayload };
