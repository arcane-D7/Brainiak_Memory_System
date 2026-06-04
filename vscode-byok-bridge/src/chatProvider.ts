import * as vscode from 'vscode';
import { Config } from './config';
import { ChatMessage, OpenAIClient } from './openaiClient';

/**
 * Bridges VS Code's language model chat provider API to a BYOK OpenAI-compatible API.
 * Uses the proposed `chatProvider` API; registration is cast to keep the build
 * green against stable @types/vscode. Runtime requires --enable-proposed-api.
 */
export class ByokChatProvider {
  constructor(
    private readonly config: Config,
    private readonly client: OpenAIClient,
  ) {}

  private readonly _onDidChange = new vscode.EventEmitter<void>();
  readonly onDidChangeLanguageModelChatInformation = this._onDidChange.event;

  /** Per-model endpoint + secret, captured during enumeration for responses. */
  private readonly modelMeta = new Map<string, { url?: string; secretId?: string }>();

  fireChange(): void {
    this._onDidChange.fire();
  }

  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  async provideLanguageModelChatInformation(_options: any, _token: vscode.CancellationToken) {
    if (!this.config.registerChatProvider) {
      this.modelMeta.clear();
      return [];
    }

    const providers = await this.config.nativeProviders();
    const takeOver = this.config.takeOverDefault;
    const scope = this.config.defaultScope;
    const loc = this.config.localizedDefaults;

    // Resolve which models we can actually serve (a key is available for them).
    this.modelMeta.clear();
    const serveable: Array<{ m: import('./nativeStore').NativeModel }> = [];
    for (const p of providers) {
      const hasKey = (p.secretId && (await this.config.hasProviderKey(p.secretId))) || (await this.config.hasApiKey());
      if (!hasKey) {
        continue;
      }
      for (const m of p.models) {
        if (!m.id) {
          continue;
        }
        this.modelMeta.set(m.id, { url: m.url, secretId: m.secretId });
        serveable.push({ m });
      }
    }

    const globalDefault = this.config.defaultModelId || serveable[0]?.m.id;

    // vscode.ChatLocation enum values: Panel=1, Terminal=2, Notebook=3, Editor=4.
    const computeIsDefault = (id: string): boolean | Record<number, boolean> | undefined => {
      if (!takeOver || !id) {
        return undefined;
      }
      if (scope === 'global') {
        return id === globalDefault ? true : undefined;
      }
      const obj: Record<number, boolean> = {};
      if (loc.panel === id) obj[1] = true;
      if (loc.terminal === id) obj[2] = true;
      if (loc.notebook === id) obj[3] = true;
      if (loc.editor === id) obj[4] = true;
      return Object.keys(obj).length ? obj : undefined;
    };

    return serveable.map(({ m }) => ({
      id: m.id,
      name: m.name,
      family: m.family || 'byok',
      version: '1.0.0',
      maxInputTokens: m.maxInputTokens ?? 128000,
      maxOutputTokens: m.maxOutputTokens ?? 8192,
      // Proposed fields: present at runtime when proposed API is enabled.
      isUserSelectable: true,
      isDefault: computeIsDefault(m.id), // marks this BYOK model as picker default
      capabilities: {
        toolCalling: m.toolCalling ?? true,
        imageInput: m.vision ?? false,
      },
    }));
  }

  async provideLanguageModelChatResponse(
    model: any,
    messages: readonly any[],
    options: any,
    progress: vscode.Progress<any>,
    token: vscode.CancellationToken,
  ): Promise<void> {
    if (!this.config.registerChatProvider) {
      throw new Error('BYOK Bridge chat routing is disabled. Enable "Route chat through this extension" and reload.');
    }

    const controller = new AbortController();
    token.onCancellationRequested(() => controller.abort());

    const oaMessages = messages.map((m) => mapMessage(m));
    const tools = mapTools(options?.tools);

    const meta = this.modelMeta.get(model.id);
    const apiKey = await this.config.resolveKey(meta?.secretId);

    const stream = this.client.streamChat(
      {
        model: model.id,
        messages: oaMessages,
        tools: tools && tools.length ? tools : undefined,
        max_tokens: model.maxOutputTokens,
      },
      controller.signal,
      { url: meta?.url, apiKey },
    );

    // Accumulate streamed tool-call argument fragments by index.
    const toolAcc = new Map<number, { id: string; name: string; args: string }>();

    for await (const chunk of stream) {
      if (token.isCancellationRequested) {
        break;
      }
      if (chunk.text) {
        progress.report(new vscode.LanguageModelTextPart(chunk.text));
      }
      if (chunk.toolCall) {
        const tc = chunk.toolCall;
        const cur = toolAcc.get(tc.index) || { id: tc.id || '', name: '', args: '' };
        if (tc.id) {
          cur.id = tc.id;
        }
        if (tc.name) {
          cur.name = tc.name;
        }
        if (tc.argsDelta) {
          cur.args += tc.argsDelta;
        }
        toolAcc.set(tc.index, cur);
      }
    }

    for (const tc of toolAcc.values()) {
      let input: any = {};
      try {
        input = tc.args ? JSON.parse(tc.args) : {};
      } catch {
        input = { _raw: tc.args };
      }
      progress.report(new vscode.LanguageModelToolCallPart(tc.id || cryptoId(), tc.name, input));
    }
  }

  async provideTokenCount(_model: any, text: any): Promise<number> {
    const str = typeof text === 'string' ? text : extractText(text);
    // Heuristic: ~4 chars per token. Good enough for budgeting.
    return Math.ceil(str.length / 4);
  }
}

function mapMessage(m: any): ChatMessage {
  // role: 1 = User, 2 = Assistant (proposed enum). Default to user.
  const role = m.role === 2 ? 'assistant' : m.role === 0 ? 'system' : 'user';
  const parts = Array.isArray(m.content) ? m.content : [m.content];

  let text = '';
  const toolCalls: any[] = [];
  let toolResultId: string | undefined;

  for (const p of parts) {
    if (p == null) {
      continue;
    }
    if (typeof p === 'string') {
      text += p;
    } else if (typeof p.value === 'string') {
      text += p.value; // LanguageModelTextPart
    } else if (p.name && (p.input !== undefined || p.callId)) {
      // LanguageModelToolCallPart
      toolCalls.push({
        id: p.callId,
        type: 'function',
        function: { name: p.name, arguments: JSON.stringify(p.input ?? {}) },
      });
    } else if (p.callId && p.content !== undefined) {
      // LanguageModelToolResultPart
      toolResultId = p.callId;
      text += extractText(p.content);
    }
  }

  if (toolResultId) {
    return { role: 'tool', tool_call_id: toolResultId, content: text };
  }
  if (toolCalls.length) {
    return { role: 'assistant', content: text, tool_calls: toolCalls };
  }
  return { role: role as ChatMessage['role'], content: text };
}

function mapTools(tools: any): any[] | undefined {
  if (!Array.isArray(tools)) {
    return undefined;
  }
  return tools.map((t) => ({
    type: 'function',
    function: {
      name: t.name,
      description: t.description,
      parameters: t.inputSchema || t.parametersSchema || { type: 'object', properties: {} },
    },
  }));
}

function extractText(content: any): string {
  if (typeof content === 'string') {
    return content;
  }
  if (Array.isArray(content)) {
    return content.map((c) => (typeof c === 'string' ? c : c?.value ?? '')).join('');
  }
  return content?.value ?? '';
}

function cryptoId(): string {
  return 'call_' + Math.random().toString(36).slice(2, 12);
}
