import * as vscode from 'vscode';
import { Config } from './config';
import { OpenAIClient } from './openaiClient';
import type { ProviderBlock } from './nativeStore';

/** Generates an 8-hex-char secret id, matching the native scheme. */
function genSecretId(): string {
  let s = '';
  for (let i = 0; i < 8; i++) {
    s += Math.floor(Math.random() * 16).toString(16);
  }
  return s;
}

/** Maps the webview's provider snapshot back into ProviderBlock[]. */
function toBlocks(raw: any): ProviderBlock[] {
  const list: any[] = Array.isArray(raw) ? raw : [];
  return list
    .map((p) => ({
      name: String(p?.name || 'Provider').trim() || 'Provider',
      vendor: 'customendpoint',
      apiType: p?.apiType || 'chat-completions',
      secretId: p?.secretId ? String(p.secretId) : undefined,
      hasKeyRef: !!p?.secretId,
      models: (Array.isArray(p?.models) ? p.models : [])
        .map((m: any) => ({
          id: String(m?.id || '').trim(),
          name: String(m?.name || m?.id || '').trim(),
          url: m?.url ? String(m.url) : undefined,
          toolCalling: m?.toolCalling !== false,
          vision: !!m?.vision,
          maxInputTokens: m?.maxInputTokens ? Number(m.maxInputTokens) : undefined,
          maxOutputTokens: m?.maxOutputTokens ? Number(m.maxOutputTokens) : undefined,
        }))
        .filter((m: any) => m.id),
    }))
    .filter((p) => p.models.length > 0 || p.secretId);
}

export class ConfigViewProvider implements vscode.WebviewViewProvider {
  public static readonly viewType = 'byokBridge.configView';
  private view?: vscode.WebviewView;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly config: Config,
    private readonly client: OpenAIClient,
    private readonly onChanged: () => void,
    private readonly healthProvider: () => Promise<{ ok: boolean; lines: string[] }>,
    private readonly statusProvider?: () => { chatActive: boolean },
  ) {}

  resolveWebviewView(view: vscode.WebviewView): void {
    this.view = view;
    view.webview.options = { enableScripts: true };
    view.webview.html = this.html(view.webview);

    view.webview.onDidReceiveMessage(async (msg) => {
      try {
        await this.handle(msg);
      } catch (err: any) {
        vscode.window.showErrorMessage(`BYOK Bridge: ${err?.message ?? err}`);
      }
      await this.post();
    });

    view.onDidChangeVisibility(() => {
      if (view.visible) {
        void this.post();
      }
    });

    void this.post();
  }

  reveal(): void {
    this.view?.show?.(true);
    void this.post();
  }

  refresh(): void {
    void this.post();
  }

  private async handle(msg: any): Promise<void> {
    switch (msg.type) {
      case 'ready':
        return;
      case 'reload':
        break;
      case 'saveBaseUrl':
        await this.config.update('baseUrl', String(msg.value || ''));
        break;
      case 'setApiKey': {
        const key = await vscode.window.showInputBox({
          prompt: 'BYOK API key',
          password: true,
          ignoreFocusOut: true,
        });
        if (key !== undefined) {
          await this.config.setApiKey(key);
        }
        break;
      }
      case 'clearApiKey':
        await this.config.setApiKey(undefined);
        break;
      case 'saveProviders':
        await this.config.saveNativeProviders(toBlocks(msg.providers));
        break;
      case 'setProviderKey':
        if (!this.config.registerChatProvider) {
          vscode.window.showInformationMessage(
            'BYOK Bridge: chat is delegated to VS Code. Set provider keys with VS Code Manage Models.',
          );
          return;
        }
        await this.setProviderKeyFlow(msg);
        return;
      case 'clearProviderKey':
        if (this.config.registerChatProvider && msg.secretId) {
          await this.config.setProviderKey(String(msg.secretId), undefined);
        }
        break;
      case 'fetchModels':
        await vscode.commands.executeCommand('byokBridge.fetchModels');
        return;
      case 'importFromCopilot':
        await vscode.commands.executeCommand('byokBridge.importFromCopilot');
        return;
      case 'saveModels': {
        const parsed = JSON.parse(msg.value);
        if (!Array.isArray(parsed)) {
          throw new Error('Models must be a JSON array.');
        }
        await this.config.update('models', parsed);
        break;
      }
      case 'saveAll': {
        if (Array.isArray(msg.providers)) {
          await this.config.saveNativeProviders(toBlocks(msg.providers));
        }
        await this.config.update('takeOverDefault', !!msg.takeOver);
        await this.config.update('defaultScope', msg.scope === 'localized' ? 'localized' : 'global');
        await this.config.update('defaultModelId', String(msg.globalDefault || ''));
        await this.config.update('localizedDefaults', msg.localized || {});
        break;
      }
      case 'toggleScope': {
        const next = this.config.defaultScope === 'global' ? 'localized' : 'global';
        await this.config.update('defaultScope', next);
        break;
      }
      case 'toggleInline':
        await this.config.update('inline.enabled', !!msg.value);
        break;
      case 'setInlineModel':
        await this.config.update('inline.model', String(msg.value || ''));
        break;
      case 'toggleEmbeddings':
        await this.config.update('embeddings.enabled', !!msg.value);
        break;
      case 'setEmbeddingsModel':
        await this.config.update('embeddings.model', String(msg.value || ''));
        break;
      case 'test':
        await this.test();
        break;
      case 'prepareTerminal':
        await vscode.commands.executeCommand('byokBridge.prepareTerminalTool');
        return;
      case 'revertTerminal':
        await vscode.commands.executeCommand('byokBridge.revertTerminalTool');
        return;
      case 'enableProposed':
        await vscode.commands.executeCommand('byokBridge.enableProposedApi');
        return;
      case 'disableProposed':
        await vscode.commands.executeCommand('byokBridge.disableProposedApi');
        return;
      case 'setWriteScope':
        await this.config.setWriteScope(msg.value === 'workspace' ? 'workspace' : 'global');
        break;
      case 'saveDefault':
        await this.config.update('takeOverDefault', !!msg.takeOver);
        await this.config.update('defaultModelId', String(msg.globalDefault || msg.modelId || ''));
        await this.config.update('defaultScope', 'global');
        break;
      case 'setRouteChat':
        await this.config.update('registerChatProvider', !!msg.value);
        void vscode.window
          .showInformationMessage(
            msg.value
              ? 'BYOK Bridge will route chat through the extension after a window reload.'
              : 'BYOK Bridge will delegate chat to VS Code (key passed directly) after a window reload.',
            'Reload Window',
          )
          .then((pick) => {
            if (pick === 'Reload Window') {
              void vscode.commands.executeCommand('workbench.action.reloadWindow');
            }
          });
        break;
      case 'health': {
        const res = await this.healthProvider();
        await this.view?.webview.postMessage({ type: 'health', ok: res.ok, lines: res.lines });
        return;
      }
    }
    this.onChanged();
  }

  private async test(): Promise<void> {
    const blocks = await this.config.nativeProviders();
    let target: { id: string; name: string; url?: string; apiKey?: string } | undefined;
    for (const b of blocks) {
      const apiKey = await this.config.resolveKey(b.secretId);
      if (!apiKey) {
        continue;
      }
      const m = b.models[0];
      if (m) {
        target = { id: m.id, name: m.name, url: m.url, apiKey };
        break;
      }
    }
    if (!target) {
      throw new Error('Add a provider with a model and an API key first.');
    }
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 20000);
    try {
      let text = '';
      for await (const c of this.client.streamChat(
        {
          model: target.id,
          messages: [{ role: 'user', content: 'Reply with the single word: OK' }],
          max_tokens: 16,
        },
        controller.signal,
        { url: target.url, apiKey: target.apiKey },
      )) {
        text += c.text || '';
      }
      vscode.window.showInformationMessage(
        `BYOK Bridge: connection OK (${target.name}) -> "${text.trim().slice(0, 40)}"`,
      );
    } finally {
      clearTimeout(timer);
    }
  }

  private async post(): Promise<void> {
    if (!this.view) {
      return;
    }
    const inline = this.config.inline;
    const embeddings = this.config.embeddings;
    const nativeTerminal = vscode.workspace
      .getConfiguration('github.copilot.chat.agent.terminal')
      .get<boolean>('enabled');
    const ruleActive = await this.hasTerminalRule();
    const hasFolder = (vscode.workspace.workspaceFolders?.length ?? 0) > 0;

    // Native provider blocks, annotated with key availability.
    const blocks = await this.config.nativeProviders();
    const providers = [];
    let totalModels = 0;
    for (const b of blocks) {
      const keyInExt = b.secretId ? await this.config.hasProviderKey(b.secretId) : false;
      totalModels += b.models.length;
      providers.push({
        name: b.name,
        secretId: b.secretId,
        hasNativeKeyRef: b.hasKeyRef,
        apiType: b.apiType,
        hasKey: this.config.registerChatProvider ? keyInExt : b.hasKeyRef,
        keyInExt,
        models: b.models.map((m) => ({
          id: m.id,
          name: m.name,
          url: m.url,
          toolCalling: m.toolCalling !== false,
          vision: !!m.vision,
          maxInputTokens: m.maxInputTokens,
          maxOutputTokens: m.maxOutputTokens,
        })),
      });
    }

    await this.view.webview.postMessage({
      type: 'state',
      baseUrl: this.config.baseUrl,
      hasApiKey: await this.config.hasApiKey(),
      providers,
      totalModels,
      anyKey: providers.some((p) => p.hasKey),
      chatActive: this.statusProvider?.().chatActive ?? false,
      routeChat: this.config.registerChatProvider,
      inline,
      embeddings,
      terminalPrepared: nativeTerminal === false && ruleActive,
      writeScope: this.config.writeScope,
      hasFolder,
      takeOverDefault: this.config.takeOverDefault,
      defaultModelId: this.config.defaultModelId,
      defaultScope: this.config.defaultScope,
      localizedDefaults: this.config.localizedDefaults,
    });
  }

  private async setProviderKeyFlow(msg: any): Promise<void> {
    const blocks = toBlocks(msg.providers);
    const idx = blocks.findIndex((b) => b.name === msg.name);
    if (idx < 0) {
      return;
    }
    let secretId = blocks[idx].secretId;
    if (!secretId) {
      secretId = genSecretId();
      blocks[idx].secretId = secretId;
    }
    const key = await vscode.window.showInputBox({
      prompt: `API key for "${msg.name}"`,
      password: true,
      ignoreFocusOut: true,
    });
    if (key === undefined) {
      return;
    }
    await this.config.setProviderKey(secretId, key.trim());
    await this.config.saveNativeProviders(blocks);
    await this.post();
  }

  private async hasTerminalRule(): Promise<boolean> {
    const folder = vscode.workspace.workspaceFolders?.[0];
    if (!folder) {
      return false;
    }
    const file = vscode.Uri.joinPath(folder.uri, '.github', 'copilot-instructions.md');
    try {
      const text = Buffer.from(await vscode.workspace.fs.readFile(file)).toString('utf8');
      return text.includes('BYOK-BRIDGE:BEGIN terminal-rule');
    } catch {
      return false;
    }
  }

  private html(webview: vscode.Webview): string {
    const nonce = String(Math.random()).slice(2);
    const csp = `default-src 'none'; style-src ${webview.cspSource} 'unsafe-inline'; script-src 'nonce-${nonce}';`;
    return /* html */ `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta http-equiv="Content-Security-Policy" content="${csp}" />
<style>
  :root {
    --bk-radius: 10px;
    --bk-radius-sm: 7px;
    --bk-gap: 10px;
    --bk-accent: var(--vscode-button-background, #3b4dd8);
    --bk-border: color-mix(in srgb, var(--vscode-foreground) 14%, transparent);
    --bk-border-strong: color-mix(in srgb, var(--vscode-foreground) 24%, transparent);
    --bk-surface: color-mix(in srgb, var(--vscode-foreground) 4%, transparent);
    --bk-surface-2: color-mix(in srgb, var(--vscode-foreground) 7%, transparent);
    --bk-ok: var(--vscode-testing-iconPassed, #3fb950);
    --bk-warn: var(--vscode-testing-iconFailed, #f85149);
  }
  * { box-sizing: border-box; }
  body {
    font-family: var(--vscode-font-family);
    font-size: 12px;
    color: var(--vscode-foreground);
    padding: 0 12px 24px;
    line-height: 1.45;
  }

  /* Sticky header with live status */
  .topbar {
    position: sticky; top: 0; z-index: 10;
    display: flex; align-items: center; gap: 8px;
    padding: 12px 2px 10px;
    margin-bottom: 4px;
    background: var(--vscode-sideBar-background, var(--vscode-editor-background));
    border-bottom: 1px solid var(--bk-border);
  }
  .topbar .logo {
    width: 22px; height: 22px; flex: 0 0 auto;
    display: grid; place-items: center;
    border-radius: 6px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--bk-accent) 90%, #fff), var(--bk-accent));
    color: #fff; font-size: 12px;
  }
  .topbar .title { font-weight: 600; font-size: 12.5px; letter-spacing: .2px; }
  .topbar .spacer { flex: 1; }

  /* Section cards */
  .section {
    border: 1px solid var(--bk-border);
    background: var(--bk-surface);
    border-radius: var(--bk-radius);
    padding: 12px 12px 14px;
    margin: 10px 0;
  }
  .section > .sec-head {
    display: flex; align-items: center; gap: 7px;
    margin: 0 0 10px;
  }
  .section > .sec-head .ic { opacity: .8; font-size: 13px; width: 16px; text-align: center; }
  .section > .sec-head h3 {
    margin: 0; font-size: 11px; font-weight: 600;
    text-transform: uppercase; letter-spacing: .6px; opacity: .85;
  }
  .section > .sec-head .sub { font-size: 10.5px; opacity: .55; font-weight: 400; text-transform: none; letter-spacing: 0; }

  /* Inputs */
  input[type=text], textarea, select {
    width: 100%;
    background: var(--vscode-input-background);
    color: var(--vscode-input-foreground);
    border: 1px solid var(--vscode-input-border, var(--bk-border-strong));
    padding: 6px 9px; border-radius: var(--bk-radius-sm);
    font-family: var(--vscode-editor-font-family);
    transition: border-color .12s ease, box-shadow .12s ease;
  }
  input[type=text]:focus, textarea:focus, select:focus {
    outline: none;
    border-color: var(--bk-accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--bk-accent) 28%, transparent);
  }
  textarea { min-height: 120px; resize: vertical; }
  select { cursor: pointer; }

  /* Buttons */
  button {
    background: var(--bk-accent);
    color: var(--vscode-button-foreground);
    border: 1px solid transparent;
    padding: 6px 12px; border-radius: var(--bk-radius-sm);
    cursor: pointer; font-size: 12px; font-weight: 500;
    display: inline-flex; align-items: center; gap: 5px;
    transition: background .12s ease, transform .06s ease, border-color .12s ease;
  }
  button:hover { background: var(--vscode-button-hoverBackground, var(--bk-accent)); }
  button:active { transform: translateY(1px); }
  button.secondary {
    background: transparent;
    color: var(--vscode-foreground);
    border-color: var(--bk-border-strong);
  }
  button.secondary:hover { background: var(--bk-surface-2); border-color: var(--bk-accent); }
  button.ghost { background: transparent; color: var(--vscode-textLink-foreground); border-color: transparent; padding: 6px 8px; }
  button.ghost:hover { background: var(--bk-surface-2); }

  .row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin: 8px 0 0; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 12px; }
  .grow { flex: 1 1 auto; }

  /* Badges / pills */
  .badge {
    display: inline-flex; align-items: center; gap: 5px;
    padding: 2px 9px; border-radius: 999px;
    font-size: 10.5px; font-weight: 600; letter-spacing: .2px;
    border: 1px solid transparent;
  }
  .badge::before { content: ''; width: 6px; height: 6px; border-radius: 50%; background: currentColor; opacity: .9; }
  .ok { color: var(--bk-ok); background: color-mix(in srgb, var(--bk-ok) 14%, transparent); border-color: color-mix(in srgb, var(--bk-ok) 35%, transparent); }
  .warn { color: var(--bk-warn); background: color-mix(in srgb, var(--bk-warn) 14%, transparent); border-color: color-mix(in srgb, var(--bk-warn) 32%, transparent); }

  .hint { opacity: .6; margin: 6px 0 0; font-size: 11px; }
  .hint code, code { background: var(--bk-surface-2); padding: 1px 5px; border-radius: 4px; font-size: 11px; }

  /* Model cards */
  #modelList { display: flex; flex-direction: column; gap: 9px; margin-top: 4px; }
  .card {
    border: 1px solid var(--bk-border);
    background: var(--bk-surface-2);
    border-radius: var(--bk-radius-sm);
    padding: 9px 10px; display: flex; flex-direction: column; gap: 7px;
    transition: border-color .12s ease;
  }
  .card:hover { border-color: var(--bk-border-strong); }
  .card .row { margin: 0; }
  .card input[type=text] { font-size: 11.5px; }

  label { display: inline-flex; align-items: center; gap: 5px; cursor: pointer; user-select: none; }
  .locrow label { margin-right: 4px; }
  .del {
    background: transparent; border: none; cursor: pointer;
    color: var(--vscode-descriptionForeground);
    padding: 2px 6px; border-radius: 6px; font-size: 13px; line-height: 1;
    flex: 0 0 auto;
  }
  .del:hover { color: var(--bk-warn); background: color-mix(in srgb, var(--bk-warn) 14%, transparent); }

  /* Toggle switch from checkbox */
  .switch { position: relative; display: inline-flex; align-items: center; gap: 8px; cursor: pointer; }
  .switch input { position: absolute; opacity: 0; width: 0; height: 0; }
  .switch .track {
    width: 32px; height: 18px; border-radius: 999px; flex: 0 0 auto;
    background: var(--bk-border-strong); transition: background .15s ease; position: relative;
  }
  .switch .track::after {
    content: ''; position: absolute; top: 2px; left: 2px;
    width: 14px; height: 14px; border-radius: 50%; background: #fff;
    transition: transform .15s ease; box-shadow: 0 1px 2px rgba(0,0,0,.3);
  }
  .switch input:checked + .track { background: var(--bk-accent); }
  .switch input:checked + .track::after { transform: translateX(14px); }

  pre { background: var(--bk-surface-2); border: 1px solid var(--bk-border); border-radius: var(--bk-radius-sm); padding: 8px 10px; }
  .divider { height: 1px; background: var(--bk-border); margin: 4px 0; }

  /* Collapsible provider groups */
  #providerList { display: flex; flex-direction: column; gap: 9px; margin-top: 10px; }
  .provider { border: 1px solid var(--bk-border); border-radius: var(--bk-radius-sm); background: var(--bk-surface-2); overflow: hidden; }
  .provider > summary {
    list-style: none; cursor: pointer; user-select: none;
    display: flex; align-items: center; gap: 8px;
    padding: 9px 10px; font-weight: 600;
  }
  .provider > summary::-webkit-details-marker { display: none; }
  .provider > summary .chev { transition: transform .15s ease; opacity: .6; font-size: 10px; }
  .provider[open] > summary .chev { transform: rotate(90deg); }
  .provider > summary .pname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .provider > summary .count { font-size: 10.5px; opacity: .55; font-weight: 400; }
  .provider .pbody { padding: 4px 10px 11px; display: flex; flex-direction: column; gap: 8px; border-top: 1px solid var(--bk-border); }
  .provider .pname-edit { font-size: 11.5px; }
  .keyrow { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
</style>
</head>
<body>
  <div class="topbar">
    <div class="logo">⌘</div>
    <span class="title">BYOK Bridge</span>
    <span class="spacer"></span>
    <span id="keyBadge" class="badge warn">no key</span>
    <span id="modelBadge" class="badge warn">0 models</span>
  </div>

  <div class="section">
    <div class="sec-head"><span class="ic">◉</span><h3>Fallback Endpoint</h3><span class="sub">global key for inline / embeddings</span></div>
    <input id="baseUrl" type="text" placeholder="https://openrouter.ai/api/v1" />
    <div class="row">
      <button id="saveBase">Save URL</button>
      <button id="setKey" class="secondary">Set API Key</button>
      <button id="clearKey" class="secondary">Clear Key</button>
    </div>
    <div class="divider" style="margin-top:12px"></div>
    <div class="row">
      <span class="hint" style="margin:0">Save settings to</span>
      <select id="writeScope" style="width:auto">
        <option value="global">Global (User)</option>
        <option value="workspace">Workspace</option>
      </select>
      <span id="scopeNote" class="hint" style="margin:0"></span>
    </div>
  </div>

  <div class="section">
    <div class="sec-head"><span class="ic">▤</span><h3>Providers &amp; Models</h3><span class="sub" id="provSub">synced to chatLanguageModels.json</span></div>
    <div id="routeNote" class="hint" style="margin-top:0"></div>
    <label class="switch" style="margin-top:8px">
      <input type="checkbox" id="routeChat" /><span class="track"></span>
      <span>Route chat through this extension (uses its own stored key)</span>
    </label>
    <div class="hint" style="margin-top:6px">Off (recommended): VS Code's native runtime owns chat and passes the file's key directly — set keys with VS Code's "Manage Models". On: the extension serves chat itself and needs a key set per provider below.</div>
    <div class="divider" style="margin-top:12px"></div>
    <div class="row">
      <button id="importCopilot" class="secondary">⇪ Reload from file</button>
      <button id="addProvider">+ Add provider</button>
    </div>
    <div id="providerList"></div>
    <div id="defaultBox">
      <div class="divider" style="margin-top:12px"></div>
      <label class="switch" style="margin-top:10px">
        <input type="checkbox" id="takeOver" /><span class="track"></span>
        <span>Use a BYOK model as the default in every chat surface</span>
      </label>
      <div class="hint" style="margin-top:6px">Pick the default with the <strong>default</strong> radio on a model above, then save. Applies to panel, terminal, notebook and editor alike. Only effective when routing chat through the extension.</div>
    </div>
    <div class="actions">
      <button id="saveAll" class="grow">Save to file</button>
      <button id="test" class="secondary">Test Connection</button>
    </div>
  </div>

  <div class="section" id="proposedSection">
    <div class="sec-head"><span class="ic">✷</span><h3>Proposed API</h3><span class="sub">required to route chat through the extension</span><span id="proposedBadge" class="badge warn" style="margin-left:auto">inactive</span></div>
    <div class="hint" style="margin-top:0">Only needed when "Route chat through this extension" is on. Writes <code>enable-proposed-api</code> into your user-level <code>argv.json</code> (no admin) and fully restarts VS Code so the chat provider activates.</div>
    <div class="row">
      <button id="enableProposed">Enable &amp; Restart</button>
      <button id="disableProposed" class="secondary">Disable</button>
    </div>
  </div>

  <div class="section">
    <div class="sec-head"><span class="ic">✦</span><h3>Inline Completions</h3><span class="sub">ghost text</span></div>
    <label class="switch"><input type="checkbox" id="inlineEnabled" /><span class="track"></span><span>Enable BYOK ghost text</span></label>
    <div class="row"><input id="inlineModel" type="text" placeholder="model id for completions" /></div>
    <div class="actions"><button id="saveInline">Save Inline</button></div>
  </div>

  <div class="section">
    <div class="sec-head"><span class="ic">▸</span><h3>Terminal Tool</h3><span class="sub" id="terminalBadge">native</span></div>
    <div class="hint" style="margin-top:0">Disables the native agent terminal tool, activates the BYOK terminal tools, and adds a rule to <code>.github/copilot-instructions.md</code> telling the agent to run shell commands via <code>#byokRun</code>.</div>
    <div class="row">
      <button id="prepTerminal">Prepare Terminal Tool</button>
      <button id="revertTerminal" class="secondary">Revert</button>
    </div>
  </div>

  <div class="section">
    <div class="sec-head"><span class="ic">⌖</span><h3>Embeddings</h3><span class="sub">own tooling only</span></div>
    <label class="switch"><input type="checkbox" id="embEnabled" /><span class="track"></span><span>Register BYOK embeddings provider</span></label>
    <div class="row"><input id="embModel" type="text" placeholder="embeddings model id" /></div>
    <div class="actions"><button id="saveEmb">Save Embeddings</button></div>
  </div>

  <div class="section">
    <div class="sec-head"><span class="ic">♥</span><h3>Health</h3></div>
    <button id="runHealth" class="secondary">Run Health Check</button>
    <pre id="healthOut" class="hint" style="white-space:pre-wrap;display:none"></pre>
  </div>

  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    const $ = (id) => document.getElementById(id);
    function send(type, value) { vscode.postMessage({ type, value }); }
    function esc(s) { return String(s == null ? '' : s).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;'); }

    const LOCS = [['panel', 'Panel'], ['terminal', 'Terminal'], ['notebook', 'Notebook'], ['editor', 'Editor']];
    let work = { providers: [], scope: 'global', globalDefault: '', localized: {}, routeChat: false };

    function snapshot() {
      return work.providers.map((p) => ({
        name: p.name, secretId: p.secretId, apiType: p.apiType,
        models: p.models.map((m) => ({
          id: m.id, name: m.name, url: m.url,
          toolCalling: m.toolCalling !== false, vision: !!m.vision,
          maxInputTokens: m.maxInputTokens, maxOutputTokens: m.maxOutputTokens,
        })),
      }));
    }
    function defaultUrl(p) {
      const m = (p.models || []).find((x) => x.url);
      return m ? m.url : '';
    }

    function renderModelCard(p, m, mi) {
      const card = document.createElement('div');
      card.className = 'card';
      card.innerHTML =
        '<div class="row">' +
          '<input data-f="name" class="grow" type="text" placeholder="Display name" value="' + esc(m.name) + '" />' +
          '<button data-act="del" class="del" title="Remove">✕</button>' +
        '</div>' +
        '<input data-f="id" type="text" placeholder="model id sent to the API" value="' + esc(m.id) + '" />' +
        '<input data-f="url" type="text" placeholder="https://host/v1/chat/completions" value="' + esc(m.url) + '" />' +
        '<div class="row">' +
          '<input data-f="maxInputTokens" type="text" placeholder="maxInput" value="' + (m.maxInputTokens ?? '') + '" />' +
          '<input data-f="maxOutputTokens" type="text" placeholder="maxOutput" value="' + (m.maxOutputTokens ?? '') + '" />' +
        '</div>' +
        '<div class="row">' +
          '<label><input data-f="toolCalling" type="checkbox" ' + (m.toolCalling !== false ? 'checked' : '') + '/> tools</label>' +
          '<label><input data-f="vision" type="checkbox" ' + (m.vision ? 'checked' : '') + '/> vision</label>' +
          '<label><input data-act="gdef" type="radio" name="gdef" ' + (work.globalDefault === m.id && m.id ? 'checked' : '') + '/> default</label>' +
        '</div>';
      card.querySelectorAll('[data-f]').forEach((el) => {
        el.addEventListener('change', () => {
          const f = el.getAttribute('data-f');
          if (el.type === 'checkbox') { m[f] = el.checked; }
          else if (f === 'maxInputTokens' || f === 'maxOutputTokens') { m[f] = el.value ? Number(el.value) : undefined; }
          else { m[f] = el.value; }
        });
      });
      card.querySelector('[data-act="del"]').onclick = () => { p.models.splice(mi, 1); p._open = true; renderProviders(); };
      const gd = card.querySelector('[data-act="gdef"]');
      if (gd) { gd.onchange = () => {
        work.globalDefault = m.id;
        vscode.postMessage({ type: 'saveDefault', takeOver: $('takeOver').checked, globalDefault: m.id });
      }; }
      return card;
    }

    function renderProviders() {
      const host = $('providerList');
      host.innerHTML = '';
      work.providers.forEach((p, pi) => {
        const det = document.createElement('details');
        det.className = 'provider';
        if (p._open) { det.open = true; }
        const keyBadge = p.hasKey ? '<span class="badge ok">key</span>' : '<span class="badge warn">no key</span>';
        const sum = document.createElement('summary');
        sum.innerHTML = '<span class="chev">▶</span><span class="pname">' + esc(p.name) + '</span>' + keyBadge +
          '<span class="count">' + p.models.length + ' model' + (p.models.length === 1 ? '' : 's') + '</span>';
        det.appendChild(sum);
        det.addEventListener('toggle', () => { p._open = det.open; });

        const body = document.createElement('div');
        body.className = 'pbody';
        const keyControls = work.routeChat
          ? '<button data-act="setkey">' + (p.hasKey ? 'Change key' : 'Set key') + '</button>' +
            (p.keyInExt ? '<button data-act="clearkey" class="secondary">Clear key</button>' : '')
          : '<span class="hint" style="margin:0">key is resolved by VS Code Manage Models</span>';
        const keyMeta = p.secretId
          ? ('secret ref · ' + esc(p.secretId) + (p.keyInExt ? ' · extension key stored' : ''))
          : 'no secret id yet';
        body.innerHTML =
          '<input data-pf="name" class="pname-edit" type="text" placeholder="Provider name" value="' + esc(p.name) + '" />' +
          '<div class="keyrow">' +
            keyControls +
            '<span class="hint" style="margin:0">' + keyMeta + '</span>' +
          '</div>' +
          '<div data-models></div>' +
          '<div class="row">' +
            '<button data-act="addmodel" class="secondary">+ Add model</button>' +
            '<button data-act="delprov" class="ghost">Remove provider</button>' +
          '</div>';
        det.appendChild(body);

        body.querySelector('[data-pf="name"]').addEventListener('change', (ev) => { p.name = ev.target.value; });
        const setKey = body.querySelector('[data-act="setkey"]');
        if (setKey) {
          setKey.onclick = () => vscode.postMessage({ type: 'setProviderKey', name: p.name, providers: snapshot() });
        }
        const clearKey = body.querySelector('[data-act="clearkey"]');
        if (clearKey) {
          clearKey.onclick = () => vscode.postMessage({ type: 'clearProviderKey', secretId: p.secretId });
        }
        body.querySelector('[data-act="addmodel"]').onclick = () => {
          p.models.push({ id: '', name: '', toolCalling: true, url: defaultUrl(p) });
          p._open = true; renderProviders();
        };
        body.querySelector('[data-act="delprov"]').onclick = () => { work.providers.splice(pi, 1); renderProviders(); };

        const mhost = body.querySelector('[data-models]');
        p.models.forEach((m, mi) => mhost.appendChild(renderModelCard(p, m, mi)));
        host.appendChild(det);
      });
    }

    $('saveBase').onclick = () => send('saveBaseUrl', $('baseUrl').value);
    $('setKey').onclick = () => send('setApiKey');
    $('clearKey').onclick = () => send('clearApiKey');
    $('addProvider').onclick = () => {
      work.providers.push({ name: 'New Provider', apiType: 'chat-completions', secretId: undefined, hasKey: false, keyInExt: false, models: [], _open: true });
      renderProviders();
    };
    $('importCopilot').onclick = () => vscode.postMessage({ type: 'reload' });
    $('saveAll').onclick = () => vscode.postMessage({
      type: 'saveAll',
      providers: snapshot(),
      takeOver: $('takeOver').checked,
      scope: 'global',
      globalDefault: work.globalDefault,
      localized: {},
    });
    $('takeOver').onchange = () => vscode.postMessage({ type: 'saveDefault', takeOver: $('takeOver').checked, globalDefault: work.globalDefault });
    $('routeChat').onchange = () => vscode.postMessage({ type: 'setRouteChat', value: $('routeChat').checked });
    $('test').onclick = () => send('test');
    $('saveInline').onclick = () => { send('toggleInline', $('inlineEnabled').checked); send('setInlineModel', $('inlineModel').value); };
    $('saveEmb').onclick = () => { send('toggleEmbeddings', $('embEnabled').checked); send('setEmbeddingsModel', $('embModel').value); };
    $('prepTerminal').onclick = () => vscode.postMessage({ type: 'prepareTerminal' });
    $('revertTerminal').onclick = () => vscode.postMessage({ type: 'revertTerminal' });
    $('enableProposed').onclick = () => vscode.postMessage({ type: 'enableProposed' });
    $('disableProposed').onclick = () => vscode.postMessage({ type: 'disableProposed' });
    $('writeScope').onchange = () => send('setWriteScope', $('writeScope').value);
    $('runHealth').onclick = () => { const o = $('healthOut'); o.style.display = 'block'; o.textContent = 'Checking...'; vscode.postMessage({ type: 'health' }); };

    window.addEventListener('message', (e) => {
      const s = e.data;
      if (s.type === 'health') {
        const o = $('healthOut'); o.style.display = 'block';
        o.textContent = (s.ok ? 'OK\\n' : 'Issues found\\n') + (s.lines || []).join('\\n');
        return;
      }
      if (s.type !== 'state') return;
      const prevOpen = {};
      work.providers.forEach((p) => { if (p._open) { prevOpen[p.name] = true; } });
      work = {
        providers: (s.providers || []).map((p) => ({
          name: p.name, apiType: p.apiType, secretId: p.secretId,
          hasNativeKeyRef: !!p.hasNativeKeyRef,
          hasKey: !!p.hasKey, keyInExt: !!p.keyInExt,
          models: JSON.parse(JSON.stringify(p.models || [])),
          _open: !!prevOpen[p.name],
        })),
        scope: 'global',
        globalDefault: s.defaultModelId || '',
        localized: {},
        routeChat: !!s.routeChat,
      };
      $('takeOver').checked = !!s.takeOverDefault;
      const sub = $('provSub'); if (sub) { sub.textContent = (s.totalModels || 0) + ' models · chatLanguageModels.json'; }
      renderProviders();
      $('baseUrl').value = s.baseUrl || '';
      $('inlineEnabled').checked = !!s.inline.enabled;
      $('inlineModel').value = s.inline.model || '';
      $('embEnabled').checked = !!s.embeddings.enabled;
      $('embModel').value = s.embeddings.model || '';
      const tb = $('terminalBadge');
      tb.textContent = s.terminalPrepared ? 'BYOK routed' : 'native';
      tb.className = 'badge ' + (s.terminalPrepared ? 'ok' : 'warn');
      $('routeChat').checked = !!s.routeChat;
      const rn = $('routeNote');
      if (rn) {
        rn.innerHTML = s.routeChat
          ? 'Chat is routed <strong>through this extension</strong> — set a key per provider below.'
          : 'Chat is <strong>delegated to VS Code</strong>. Keys you set in VS Code\\'s Manage Models are passed directly; no key needed here.';
      }
      const db = $('defaultBox'); if (db) { db.style.display = s.routeChat ? 'block' : 'none'; }
      const ps = $('proposedSection'); if (ps) { ps.style.display = s.routeChat ? 'block' : 'none'; }
      const pb = $('proposedBadge');
      if (pb) { pb.textContent = s.chatActive ? 'active' : 'inactive'; pb.className = 'badge ' + (s.chatActive ? 'ok' : 'warn'); }
      const ws = $('writeScope');
      ws.value = s.hasFolder ? (s.writeScope || 'global') : 'global';
      ws.querySelector('option[value="workspace"]').disabled = !s.hasFolder;
      $('scopeNote').textContent = s.hasFolder
        ? (s.writeScope === 'workspace' ? '(.vscode/settings.json)' : '(user settings)')
        : '(open a folder for workspace scope)';
      const kb = $('keyBadge'); kb.textContent = s.anyKey ? 'key set' : 'no key';
      kb.className = 'badge ' + (s.anyKey ? 'ok' : 'warn');
      const mb = $('modelBadge'); const n = s.totalModels || 0;
      mb.textContent = n + ' model' + (n === 1 ? '' : 's');
      mb.className = 'badge ' + (n > 0 ? 'ok' : 'warn');
    });
    send('ready');
  </script>
</body>
</html>`;
  }
}
