import { Config } from './config';

export interface ChatMessage {
  role: 'system' | 'user' | 'assistant' | 'tool';
  content: string;
  tool_call_id?: string;
  tool_calls?: any[];
  name?: string;
}

export interface ChatRequest {
  model: string;
  messages: ChatMessage[];
  tools?: any[];
  temperature?: number;
  max_tokens?: number;
  stream?: boolean;
}

// loggin

export interface StreamChunk {
  text?: string;
  toolCall?: { id?: string; index: number; name?: string; argsDelta?: string };
}

function joinUrl(base: string, path: string): string {
  let b = base.trim();
  if (b.endsWith('/')) {
    b = b.slice(0, -1);
  }
  // If base already ends with a version segment (/v1, /v2 ...) just append the path.
  if (/\/v\d+$/.test(b)) {
    return `${b}${path}`;
  }
  return `${b}/v1${path}`;
}

export interface CallOptions {
  /** Full endpoint URL override (e.g. https://host/v1/chat/completions). */
  url?: string;
  /** Per-call API key override (provider key). */
  apiKey?: string;
}

/** Minimal OpenAI-compatible client (chat, completions, embeddings) with SSE streaming. */
export class OpenAIClient {
  constructor(private readonly config: Config) {}

  private async headers(apiKeyOverride?: string): Promise<Record<string, string>> {
    const key = apiKeyOverride ?? (await this.config.getApiKey());
    const h: Record<string, string> = {
      'Content-Type': 'application/json',
      ...this.config.extraHeaders,
    };
    if (key) {
      h['Authorization'] = `Bearer ${key}`;
    }
    return h;
  }

  /** Resolves an endpoint: a full override url, else baseUrl + path. */
  private endpoint(path: string, opts?: CallOptions): string {
    if (opts?.url) {
      // Replace the known sub-path so /chat/completions and /completions and
      // /embeddings all resolve from the same provider base url.
      return opts.url.replace(/\/(chat\/completions|completions|embeddings)\/?$/, path);
    }
    return joinUrl(this.config.baseUrl, path);
  }

  /** Stream a chat completion. Yields incremental text/tool-call deltas. */
  async *streamChat(
    req: ChatRequest,
    signal: AbortSignal,
    opts?: CallOptions,
  ): AsyncGenerator<StreamChunk, void, unknown> {
    const url = this.endpoint('/chat/completions', opts);
    const res = await fetch(url, {
      method: 'POST',
      headers: await this.headers(opts?.apiKey),
      body: JSON.stringify({ ...req, stream: true }),
      signal,
    });
    if (!res.ok || !res.body) {
      const detail = await safeText(res);
      throw new Error(`BYOK chat request failed (${res.status}): ${detail}`);
    }

    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    while (true) {
      const { value, done } = await reader.read();
      if (done) {
        break;
      }
      buffer += decoder.decode(value, { stream: true });
      let nl: number;
      while ((nl = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, nl).trim();
        buffer = buffer.slice(nl + 1);
        if (!line.startsWith('data:')) {
          continue;
        }
        const data = line.slice(5).trim();
        if (data === '[DONE]') {
          return;
        }
        let json: any;
        try {
          json = JSON.parse(data);
        } catch {
          continue;
        }
        const delta = json.choices?.[0]?.delta;
        if (!delta) {
          continue;
        }
        if (typeof delta.content === 'string' && delta.content.length) {
          yield { text: delta.content };
        }
        if (Array.isArray(delta.tool_calls)) {
          for (const tc of delta.tool_calls) {
            yield {
              toolCall: {
                index: tc.index ?? 0,
                id: tc.id,
                name: tc.function?.name,
                argsDelta: tc.function?.arguments,
              },
            };
          }
        }
      }
    }
  }

  /** Non-streaming text completion used for inline suggestions. */
  async complete(
    model: string,
    prompt: string,
    suffix: string,
    maxTokens: number,
    mode: 'chat' | 'completions',
    signal: AbortSignal,
  ): Promise<string> {
    if (mode === 'completions') {
      const url = joinUrl(this.config.baseUrl, '/completions');
      const res = await fetch(url, {
        method: 'POST',
        headers: await this.headers(),
        body: JSON.stringify({
          model,
          prompt,
          suffix: suffix || undefined,
          max_tokens: maxTokens,
          temperature: 0.1,
          stream: false,
        }),
        signal,
      });
      if (!res.ok) {
        throw new Error(`BYOK completion failed (${res.status}): ${await safeText(res)}`);
      }
      const json: any = await res.json();
      return json.choices?.[0]?.text ?? '';
    }

    // chat mode: ask the model to continue the code between prefix and suffix.
    const url = joinUrl(this.config.baseUrl, '/chat/completions');
    const res = await fetch(url, {
      method: 'POST',
      headers: await this.headers(),
      body: JSON.stringify({
        model,
        max_tokens: maxTokens,
        temperature: 0.1,
        stream: false,
        messages: [
          {
            role: 'system',
            content:
              'You are a code completion engine. Continue the code at <CURSOR>. Output ONLY the raw code that should be inserted, with no explanations and no markdown fences.',
          },
          {
            role: 'user',
            content: `${prompt}<CURSOR>${suffix}`,
          },
        ],
      }),
      signal,
    });
    if (!res.ok) {
      throw new Error(`BYOK completion failed (${res.status}): ${await safeText(res)}`);
    }
    const json: any = await res.json();
    let text: string = json.choices?.[0]?.message?.content ?? '';
    text = stripFences(text);
    return text;
  }

  async embed(model: string, input: string[], signal: AbortSignal): Promise<number[][]> {
    const url = joinUrl(this.config.baseUrl, '/embeddings');
    const res = await fetch(url, {
      method: 'POST',
      headers: await this.headers(),
      body: JSON.stringify({ model, input }),
      signal,
    });
    if (!res.ok) {
      throw new Error(`BYOK embeddings failed (${res.status}): ${await safeText(res)}`);
    }
    const json: any = await res.json();
    return (json.data || []).map((d: any) => d.embedding as number[]);
  }

  /**
   * Lists models from the OpenAI-compatible `/models` endpoint and maps them to
   * ChatModelDef. Supports the OpenAI shape (`data: [{ id }]`) and the richer
   * OpenRouter shape (`data: [{ id, name, context_length,
   * top_provider.max_completion_tokens, architecture.modality }]`).
   */
  async listModels(signal?: AbortSignal): Promise<import('./config').ChatModelDef[]> {
    const url = joinUrl(this.config.baseUrl, '/models');
    const res = await fetch(url, { method: 'GET', headers: await this.headers(), signal });
    if (!res.ok) {
      throw new Error(`BYOK list models failed (${res.status}): ${await safeText(res)}`);
    }
    const json: any = await res.json();
    const rows: any[] = Array.isArray(json?.data) ? json.data : Array.isArray(json) ? json : [];
    const out: import('./config').ChatModelDef[] = [];
    for (const m of rows) {
      const id: string = typeof m?.id === 'string' ? m.id : '';
      if (!id) {
        continue;
      }
      const name: string = typeof m?.name === 'string' && m.name ? m.name : id;
      const ctx = Number(m?.context_length ?? m?.context_window);
      const maxOut = Number(m?.top_provider?.max_completion_tokens ?? m?.max_output_tokens);
      const modality: string = String(m?.architecture?.modality ?? '');
      const params = m?.architecture?.input_modalities ?? m?.supported_parameters ?? [];
      const vision =
        modality.includes('image') ||
        (Array.isArray(params) && params.includes('image'));
      const toolCalling = Array.isArray(m?.supported_parameters)
        ? m.supported_parameters.includes('tools')
        : true;
      const def: import('./config').ChatModelDef = { id, name, toolCalling };
      if (Number.isFinite(ctx) && ctx > 0) {
        def.maxInputTokens = ctx;
      }
      if (Number.isFinite(maxOut) && maxOut > 0) {
        def.maxOutputTokens = maxOut;
      }
      if (vision) {
        def.vision = true;
      }
      out.push(def);
    }
    out.sort((a, b) => a.name.localeCompare(b.name));
    return out;
  }
}

async function safeText(res: Response): Promise<string> {
  try {
    return (await res.text()).slice(0, 500);
  } catch {
    return res.statusText;
  }
}

function stripFences(text: string): string {
  const fence = text.match(/^```[a-zA-Z0-9]*\n([\s\S]*?)\n```$/);
  return fence ? fence[1] : text;
}
