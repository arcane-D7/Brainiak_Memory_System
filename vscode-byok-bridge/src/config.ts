import * as vscode from 'vscode';
import {
  listProviders,
  readRawDoc,
  flatModels,
  writeProviders,
  ProviderBlock,
  NativeModel,
} from './nativeStore';

const SECRET_KEY = 'byokBridge.apiKey';

export interface ChatModelDef {
  id: string;
  name: string;
  family?: string;
  maxInputTokens?: number;
  maxOutputTokens?: number;
  toolCalling?: boolean;
  vision?: boolean;
  thinking?: boolean;
}

export class Config {
  constructor(private readonly context: vscode.ExtensionContext) {}

  private get cfg() {
    return vscode.workspace.getConfiguration('byokBridge');
  }

  get baseUrl(): string {
    return (this.cfg.get<string>('baseUrl') || '').trim();
  }

  get models(): ChatModelDef[] {
    return this.cfg.get<ChatModelDef[]>('models') || [];
  }

  /** Id of the model that should become the picker default (empty = first model). */
  get defaultModelId(): string {
    return (this.cfg.get<string>('defaultModelId') || '').trim();
  }

  /** When true, our default model is marked default for every chat location. */
  get takeOverDefault(): boolean {
    return this.cfg.get<boolean>('takeOverDefault') ?? false;
  }

  /**
   * When true, the extension registers its OWN chat provider and routes chat
   * through its HTTP client (needs a key stored in the extension). When false
   * (default), chat is delegated to VS Code's native customendpoint runtime,
   * which resolves the `${input:chat.lm.secret.*}` key itself and calls the API
   * directly — no key duplication and no double entries in the picker.
   */
  get registerChatProvider(): boolean {
    return this.cfg.get<boolean>('registerChatProvider') ?? false;
  }

  /** 'global' = one default everywhere; 'localized' = per chat-location defaults. */
  get defaultScope(): 'global' | 'localized' {
    return this.cfg.get<string>('defaultScope') === 'localized' ? 'localized' : 'global';
  }

  /** Per-location default model ids (used when defaultScope === 'localized'). */
  get localizedDefaults(): { panel?: string; terminal?: string; notebook?: string; editor?: string } {
    return this.cfg.get<Record<string, string>>('localizedDefaults') || {};
  }

  get extraHeaders(): Record<string, string> {
    return this.cfg.get<Record<string, string>>('requestHeaders') || {};
  }

  get inline() {
    return {
      enabled: this.cfg.get<boolean>('inline.enabled') ?? false,
      model: (this.cfg.get<string>('inline.model') || '').trim(),
      mode: this.cfg.get<'chat' | 'completions'>('inline.mode') || 'chat',
      maxTokens: this.cfg.get<number>('inline.maxTokens') ?? 256,
      debounceMs: this.cfg.get<number>('inline.debounceMs') ?? 350,
    };
  }

  get embeddings() {
    return {
      enabled: this.cfg.get<boolean>('embeddings.enabled') ?? false,
      model: (this.cfg.get<string>('embeddings.model') || '').trim(),
    };
  }

  async getApiKey(): Promise<string | undefined> {
    return this.context.secrets.get(SECRET_KEY);
  }

  async setApiKey(value: string | undefined): Promise<void> {
    if (value && value.length > 0) {
      await this.context.secrets.store(SECRET_KEY, value);
    } else {
      await this.context.secrets.delete(SECRET_KEY);
    }
  }

  async hasApiKey(): Promise<boolean> {
    return !!(await this.getApiKey());
  }

  // --- Per-provider keys, stored under the native secret id scheme so the
  // extension's own outbound calls reuse the same identifier as the file. ---

  private providerSecretKey(secretId: string): string {
    return `chat.lm.secret.${secretId}`;
  }

  async getProviderKey(secretId: string): Promise<string | undefined> {
    return this.context.secrets.get(this.providerSecretKey(secretId));
  }

  async setProviderKey(secretId: string, value: string | undefined): Promise<void> {
    const key = this.providerSecretKey(secretId);
    if (value && value.length > 0) {
      await this.context.secrets.store(key, value);
    } else {
      await this.context.secrets.delete(key);
    }
  }

  async hasProviderKey(secretId: string): Promise<boolean> {
    return !!(await this.getProviderKey(secretId));
  }

  /**
   * Resolves the API key for an outbound call: the provider-scoped key (by
   * secret id) when available, otherwise the global key as a fallback.
   */
  async resolveKey(secretId?: string): Promise<string | undefined> {
    if (secretId) {
      const k = await this.getProviderKey(secretId);
      if (k) {
        return k;
      }
    }
    return this.getApiKey();
  }

  // --- Native chatLanguageModels.json access (single source of truth). ---

  async nativeProviders(): Promise<ProviderBlock[]> {
    return listProviders(await readRawDoc(this.context));
  }

  async nativeModels(): Promise<NativeModel[]> {
    return flatModels(await this.nativeProviders());
  }

  async saveNativeProviders(providers: ProviderBlock[]): Promise<void> {
    await writeProviders(this.context, providers);
  }

  /**
   * Where the extension writes its settings. 'workspace' falls back to
   * 'global' when no folder is open. Persisted in globalState so it is not
   * itself subject to the scope it controls.
   */
  get writeScope(): 'global' | 'workspace' {
    return this.context.globalState.get<string>('byokBridge.writeScope') === 'workspace'
      ? 'workspace'
      : 'global';
  }

  async setWriteScope(scope: 'global' | 'workspace'): Promise<void> {
    await this.context.globalState.update('byokBridge.writeScope', scope);
  }

  /** Effective configuration target, honoring writeScope and folder availability. */
  get target(): vscode.ConfigurationTarget {
    if (this.writeScope === 'workspace' && (vscode.workspace.workspaceFolders?.length ?? 0) > 0) {
      return vscode.ConfigurationTarget.Workspace;
    }
    return vscode.ConfigurationTarget.Global;
  }

  async update<T>(key: string, value: T): Promise<void> {
    await this.cfg.update(key, value, this.target);
  }
}
