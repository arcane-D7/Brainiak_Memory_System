/**
 * Brainiak chat session provider (picker mode).
 *
 * Registers `brainiak` as a first-class chat session type in the VS Code
 * agent picker (alongside Local / Copilot CLI / Claude), using the
 * `chatSessionsProvider` proposed API — the same mechanism Copilot Chat
 * uses for its Claude Code and Copilot CLI integrations.
 *
 * Sessions are backed by the Brainiak harness REST API.
 */
import * as vscode from "vscode";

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

interface StoredSession {
  session_id: string;
  task: string;
  status: string;
  updated_at: string;
}

class BrainiakClient {
  private endpoint: string;

  constructor() {
    this.endpoint = vscode.workspace
      .getConfiguration("brainiak")
      .get<string>("endpoint", "http://127.0.0.1:7747");
  }

  private async key(): Promise<string> {
    const configured = vscode.workspace
      .getConfiguration("brainiak")
      .get<string>("apiKey");
    if (configured) return configured;
    if (this.isLoopback()) {
      try {
        const res = await fetch(`${this.endpoint}/api/v1/local-key`);
        if (res.ok) {
          const body = (await res.json()) as { key?: string };
          return body.key ?? "";
        }
      } catch {
        /* fall through */
      }
    }
    return "";
  }

  private isLoopback(): boolean {
    try {
      const url = new URL(this.endpoint);
      return ["127.0.0.1", "localhost", "[::1]", "::1"].includes(url.hostname);
    } catch {
      return false;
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
}

function eventToChunk(e: HarnessEvent): string | undefined {
  switch (e.event) {
    case "tool_call_started":
      return `⚙️ \`${e.tool}\` …`;
    case "tool_call_finished":
      return e.status === "success"
        ? `✅ \`${e.tool}\` (${e.duration_ms ?? 0}ms)`
        : `❌ \`${e.tool}\` — ${e.status}`;
    case "thinking":
      return `🧠 ${e.effort ? `effort: ${e.effort}` : ""}${e.rationale ? ` — ${e.rationale}` : ""}`;
    case "compaction_applied":
      return `🗜️ compacted ${e.messages_compacted} msgs (~${e.tokens_saved} tokens)`;
    case "error":
      return `⚠️ ${e.message}`;
    default:
      return undefined;
  }
}

/** Run a task through the harness and stream events into the chat response. */
async function runHarnessTask(
  client: BrainiakClient,
  task: string,
  response: vscode.ChatResponseStream,
  token: vscode.CancellationToken,
): Promise<void> {
  response.progress("Starting Brainiak harness…");
  const started = (await client.post("/api/v1/harness/run", {
    task,
    max_steps: 25,
  })) as {
    session_id?: string;
    events?: HarnessEvent[];
    summary?: string;
    status?: string;
  };
  for (const e of started.events ?? []) {
    if (token.isCancellationRequested) break;
    const chunk = eventToChunk(e);
    if (chunk) response.markdown(chunk + "\n\n");
  }
  response.markdown(
    `\n**${started.status ?? "completed"}** — ${started.summary ?? ""}`,
  );
}

export function registerBrainiakChatSessions(
  context: vscode.ExtensionContext,
): void {
  const chatApi = vscode.chat as unknown as {
    registerChatSessionContentProvider?: (
      scheme: string,
      provider: unknown,
      participant: vscode.ChatParticipant,
      capabilities?: unknown,
    ) => vscode.Disposable;
  };

  // The chatSessionsProvider proposed API must be available (enabled via
  // enabledApiProposals; requires a compatible VS Code build).
  if (!chatApi.registerChatSessionContentProvider) {
    return;
  }

  const client = new BrainiakClient();

  // The default participant runs the harness for new requests in the
  // session editor opened from the picker.
  const participant = vscode.chat.createChatParticipant(
    "brainiak.sessions",
    async (request, _chatContext, response, token) => {
      try {
        await runHarnessTask(client, request.prompt, response, token);
      } catch (err) {
        response.markdown(`⚠️ ${String(err)}`);
      }
    },
  );
  participant.iconPath = vscode.Uri.joinPath(
    context.extensionUri,
    "media",
    "icon.svg",
  );

  const contentProvider = {
    async provideChatSessionContent(
      resource: vscode.Uri,
      _token: vscode.CancellationToken,
    ): Promise<unknown> {
      const sessionId = resource.path.slice(1);
      return {
        title: `Brainiak ${sessionId.slice(0, 8)}`,
        history: [],
        requestHandler: async (
          request: vscode.ChatRequest,
          _ctx: unknown,
          response: vscode.ChatResponseStream,
          tok: vscode.CancellationToken,
        ) => {
          try {
            await runHarnessTask(client, request.prompt, response, tok);
          } catch (err) {
            response.markdown(`⚠️ ${String(err)}`);
          }
        },
      };
    },
  };

  const disposable = chatApi.registerChatSessionContentProvider(
    "brainiak",
    contentProvider,
    participant,
    {
      supportsFileAttachments: false,
      supportsImageAttachments: false,
    },
  );
  context.subscriptions.push(disposable);
}
