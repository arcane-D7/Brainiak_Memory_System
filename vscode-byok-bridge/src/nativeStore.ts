import * as vscode from 'vscode';
import type { ChatModelDef } from './config';

/** A model entry as stored inside a native provider block. */
export interface NativeModel extends ChatModelDef {
  /** Full endpoint URL (e.g. https://host/v1/chat/completions). */
  url?: string;
  /** Provider block this model belongs to (display only). */
  provider?: string;
  /** Secret id resolving the provider's API key. */
  secretId?: string;
  streaming?: boolean;
}

/** A `customendpoint` provider block from chatLanguageModels.json. */
export interface ProviderBlock {
  /** Display name of the provider block. */
  name: string;
  /** Vendor, always `customendpoint` for blocks we manage. */
  vendor: string;
  /** apiType, usually `chat-completions`. */
  apiType?: string;
  /** Secret id parsed from the `${input:chat.lm.secret.<id>}` reference. */
  secretId?: string;
  /** True when the block declares an apiKey reference in the file. */
  hasKeyRef: boolean;
  models: NativeModel[];
}

const SECRET_REF = /^\$\{input:chat\.lm\.secret\.(.+)\}$/;

/** Builds the `${input:chat.lm.secret.<id>}` reference string for a secret id. */
export function secretRef(id: string): string {
  return `\${input:chat.lm.secret.${id}}`;
}

/** Extracts the secret id from an apiKey reference, or undefined. */
export function parseSecretId(apiKey: unknown): string | undefined {
  if (typeof apiKey !== 'string') {
    return undefined;
  }
  const m = SECRET_REF.exec(apiKey.trim());
  return m ? m[1] : undefined;
}

/** Location of VS Code's native BYOK config in the User data folder. */
export function getNativeFileUri(context: vscode.ExtensionContext): vscode.Uri {
  // globalStorageUri = <userData>/User/globalStorage/<extId> -> up twice = User.
  const userDir = vscode.Uri.joinPath(context.globalStorageUri, '..', '..');
  return vscode.Uri.joinPath(userDir, 'chatLanguageModels.json');
}

/** Reads and parses the raw native doc (array of vendor blocks). Empty if absent. */
export async function readRawDoc(context: vscode.ExtensionContext): Promise<unknown[]> {
  const uri = getNativeFileUri(context);
  let raw: string;
  try {
    raw = Buffer.from(await vscode.workspace.fs.readFile(uri)).toString('utf8');
  } catch {
    return [];
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (err) {
    throw new Error(
      `could not parse chatLanguageModels.json: ${err instanceof Error ? err.message : String(err)}`,
    );
  }
  return Array.isArray(parsed) ? parsed : [];
}

/** Maps a raw block's models to NativeModel, carrying url/provider/secretId. */
function mapModels(rawModels: unknown, providerName: string, secretId?: string): NativeModel[] {
  if (!Array.isArray(rawModels)) {
    return [];
  }
  const out: NativeModel[] = [];
  for (const m of rawModels as Record<string, unknown>[]) {
    const id = typeof m?.id === 'string' ? m.id : '';
    if (!id) {
      continue;
    }
    out.push({
      id,
      name: typeof m?.name === 'string' && m.name ? (m.name as string) : id,
      url: typeof m?.url === 'string' ? (m.url as string) : undefined,
      toolCalling: m?.toolCalling !== false,
      vision: !!m?.vision,
      maxInputTokens: numOrUndef(m?.maxInputTokens),
      maxOutputTokens: numOrUndef(m?.maxOutputTokens),
      streaming: m?.streaming === undefined ? undefined : !!m.streaming,
      provider: providerName,
      secretId,
    });
  }
  return out;
}

function numOrUndef(v: unknown): number | undefined {
  const n = Number(v);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

/** Returns only the `customendpoint` provider blocks, normalized. */
export function listProviders(doc: unknown[]): ProviderBlock[] {
  const out: ProviderBlock[] = [];
  for (const block of doc as Record<string, unknown>[]) {
    if (block?.vendor !== 'customendpoint') {
      continue;
    }
    const name = typeof block?.name === 'string' ? (block.name as string) : 'Unnamed provider';
    const secretId = parseSecretId(block?.apiKey);
    out.push({
      name,
      vendor: 'customendpoint',
      apiType: typeof block?.apiType === 'string' ? (block.apiType as string) : 'chat-completions',
      secretId,
      hasKeyRef: typeof block?.apiKey === 'string' && (block.apiKey as string).length > 0,
      models: mapModels(block?.models, name, secretId),
    });
  }
  return out;
}

/** Flattens every model across providers into a single list. */
export function flatModels(providers: ProviderBlock[]): NativeModel[] {
  return providers.flatMap((p) => p.models);
}

/**
 * Rebuilds the native doc from the given providers, preserving any
 * non-customendpoint blocks (such as the `copilot` built-in block) and the
 * original ordering of preserved blocks first, then our managed providers.
 */
export async function writeProviders(
  context: vscode.ExtensionContext,
  providers: ProviderBlock[],
): Promise<void> {
  const doc = await readRawDoc(context);
  const preserved = (doc as Record<string, unknown>[]).filter((b) => b?.vendor !== 'customendpoint');

  const managed = providers.map((p) => {
    const block: Record<string, unknown> = {
      name: p.name,
      vendor: 'customendpoint',
    };
    if (p.secretId) {
      block.apiKey = secretRef(p.secretId);
    }
    block.apiType = p.apiType || 'chat-completions';
    block.models = p.models.map((m) => {
      const entry: Record<string, unknown> = { id: m.id, name: m.name };
      if (m.url) {
        entry.url = m.url;
      }
      entry.toolCalling = m.toolCalling !== false;
      entry.vision = !!m.vision;
      if (m.maxInputTokens) {
        entry.maxInputTokens = m.maxInputTokens;
      }
      if (m.maxOutputTokens) {
        entry.maxOutputTokens = m.maxOutputTokens;
      }
      if (m.streaming !== undefined) {
        entry.streaming = m.streaming;
      }
      return entry;
    });
    return block;
  });

  const next = [...preserved, ...managed];
  const uri = getNativeFileUri(context);
  const text = JSON.stringify(next, null, '\t') + '\n';
  await vscode.workspace.fs.writeFile(uri, Buffer.from(text, 'utf8'));
}
