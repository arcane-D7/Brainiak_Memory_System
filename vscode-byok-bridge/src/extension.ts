import * as vscode from 'vscode';
import * as os from 'os';
import * as path from 'path';
import * as fs from 'fs';
import { spawn } from 'child_process';
import { Config, ChatModelDef } from './config';
import { OpenAIClient } from './openaiClient';
import { ByokChatProvider } from './chatProvider';
import { ByokInlineProvider } from './inlineProvider';
import { ByokEmbeddingsProvider } from './embeddingsProvider';
import { ConfigViewProvider } from './configView';
import { HealthCheck, HealthReport } from './healthCheck';
import { TerminalRunner, ByokRunCommandTool, ByokGetOutputTool } from './terminalTool';

let chatRegistration: vscode.Disposable | undefined;
let inlineRegistration: vscode.Disposable | undefined;
let embeddingsRegistration: vscode.Disposable | undefined;

export function activate(context: vscode.ExtensionContext): void {
  const config = new Config(context);
  const client = new OpenAIClient(config);
  const chatProvider = new ByokChatProvider(config, client);
  const inlineLog = vscode.window.createOutputChannel('BYOK Bridge · Inline');
  context.subscriptions.push(inlineLog);
  inlineLog.appendLine('[init] BYOK Bridge inline logging started');
  // Also log to a temp file so we can debug even if the output channel is missing
  const tmpDir = process.env.TEMP || process.env.TMP || os.tmpdir();
  const startupLog = path.join(tmpDir, 'byok-bridge-startup.log');
  safeAppendStartupLog(startupLog, 'Extension activate() started');
  safeAppendStartupLog(startupLog, `execPath=${vscode.env.appName} ${vscode.version}`);
  safeAppendStartupLog(startupLog, 'inlineLog created and pushed to subscriptions');
  const inlineProvider = new ByokInlineProvider(config, client, inlineLog);
  const embeddingsProvider = new ByokEmbeddingsProvider(config, client);
  const health = new HealthCheck(context, config, client);
  const output = vscode.window.createOutputChannel('BYOK Bridge');
  context.subscriptions.push(output);

  const state = { chat: false, inline: false };

  async function runHealth(probeApi: boolean): Promise<{
    report: HealthReport;
    ok: boolean;
    lines: string[];
  }> {
    const report = await health.run({
      chatProviderRegistered: state.chat,
      inlineRegistered: state.inline,
      probeApi,
    });
    const { ok, lines } = health.summarize(report);
    return { report, ok, lines };
  }

  const view = new ConfigViewProvider(context, config, client, () => applyRegistrations(), () =>
    runHealth(true),
    () => ({ chatActive: state.chat }),
  );

  context.subscriptions.push(
    vscode.window.registerWebviewViewProvider(ConfigViewProvider.viewType, view, {
      webviewOptions: { retainContextWhenHidden: true },
    }),
  );

  // --- Chat provider (proposed `chatProvider` API) ---
  // Only register our own provider when the user opts in. By default we delegate
  // chat to VS Code's native customendpoint runtime, which resolves the file's
  // `${input:chat.lm.secret.*}` key directly — no key duplication, no double
  // entries in the model picker.
  // Still register the contributed provider so VS Code does not wait forever
  // on a provider declared in package.json. When routing is off, it returns no models.
  const lm: any = vscode.lm as any;
  if (typeof lm.registerLanguageModelChatProvider === 'function') {
    try {
      chatRegistration = lm.registerLanguageModelChatProvider('byok', chatProvider);
      if (chatRegistration) {
        context.subscriptions.push(chatRegistration);
        state.chat = true;
      }
    } catch (err) {
      console.error('[BYOK Bridge] chat provider registration failed:', err);
      void vscode.window.showWarningMessage(
        'BYOK Bridge: could not register the chat provider. Launch with --enable-proposed-api brainiak.byok-copilot-bridge.',
      );
    }
  } else if (config.registerChatProvider) {
    void vscode.window.showWarningMessage(
      'BYOK Bridge: language model chat provider API unavailable. Enable proposed API to expose BYOK chat models.',
    );
  }

  // --- Terminal tools (stable Language Model Tools API) ---
  // These let the agent run shell commands so their output is interpreted by
  // the model selected in chat (within the same turn) instead of the CLI auto.
  const terminalRunner = new TerminalRunner();
  context.subscriptions.push(terminalRunner);
  if (typeof vscode.lm.registerTool === 'function') {
    try {
      context.subscriptions.push(
        vscode.lm.registerTool('byok_run_command', new ByokRunCommandTool(terminalRunner)),
        vscode.lm.registerTool('byok_get_terminal_output', new ByokGetOutputTool(terminalRunner)),
      );
    } catch (err) {
      console.error('[BYOK Bridge] terminal tool registration failed:', err);
    }
  }

  function applyRegistrations(): void {
    chatProvider.fireChange();

    // Inline completions (stable API).
    inlineRegistration?.dispose();
    inlineRegistration = undefined;
    state.inline = false;
    if (config.inline.enabled) {
      inlineRegistration = vscode.languages.registerInlineCompletionItemProvider(
        { pattern: '**' },
        inlineProvider,
      );
      context.subscriptions.push(inlineRegistration);
      state.inline = true;
      inlineLog.appendLine(`[register] inline provider active (model=${config.inline.model || 'none'})`);
    } else {
      inlineLog.appendLine(`[register] inline provider skipped (enabled=${config.inline.enabled} model=${config.inline.model || 'none'})`);
    }

    // Embeddings (proposed API).
    embeddingsRegistration?.dispose();
    embeddingsRegistration = undefined;
    if (config.embeddings.enabled && config.embeddings.model) {
      const reg = lm.registerEmbeddingsProvider;
      if (typeof reg === 'function') {
        try {
          embeddingsRegistration = reg.call(lm, 'byok-embeddings', embeddingsProvider);
          if (embeddingsRegistration) {
            context.subscriptions.push(embeddingsRegistration);
          }
        } catch (err) {
          console.error('[BYOK Bridge] embeddings registration failed:', err);
        }
      }
    }
  }

  // Commands.
  context.subscriptions.push(
    vscode.commands.registerCommand('byokBridge.openConfig', () => view.reveal()),
    vscode.commands.registerCommand('byokBridge.manageModels', () => view.reveal()),
    vscode.commands.registerCommand('byokBridge.refresh', () => {
      applyRegistrations();
      view.refresh();
    }),
    vscode.commands.registerCommand('byokBridge.fetchModels', async () => {
      if (!config.baseUrl) {
        vscode.window.showWarningMessage('BYOK Bridge: set a Base URL first.');
        return;
      }
      try {
        const fetched = await vscode.window.withProgress(
          { location: vscode.ProgressLocation.Notification, title: 'BYOK Bridge: fetching models…' },
          () => client.listModels(),
        );
        if (fetched.length === 0) {
          vscode.window.showWarningMessage('BYOK Bridge: endpoint returned no models.');
          return;
        }
        // Merge: keep existing custom entries, add newly discovered ids.
        const existing = config.models;
        const byId = new Map(existing.map((m) => [m.id, m]));
        let added = 0;
        for (const m of fetched) {
          if (!byId.has(m.id)) {
            byId.set(m.id, m);
            added++;
          }
        }
        const merged = Array.from(byId.values()).sort((a, b) => a.name.localeCompare(b.name));
        await config.update('models', merged);
        chatProvider.fireChange();
        view.refresh();
        vscode.window.showInformationMessage(
          `BYOK Bridge: ${added} new model(s) added (${merged.length} total).`,
        );
      } catch (err) {
        vscode.window.showErrorMessage(`BYOK Bridge: ${err instanceof Error ? err.message : String(err)}`);
      }
    }),
    vscode.commands.registerCommand('byokBridge.importFromCopilot', async () => {
      try {
        const result = await importModelsFromCopilot(context);
        if (!result) {
          vscode.window.showWarningMessage(
            "BYOK Bridge: no Copilot model config found (chatLanguageModels.json).",
          );
          return;
        }
        const { models: imported, baseUrl } = result;
        if (imported.length === 0) {
          vscode.window.showWarningMessage('BYOK Bridge: no custom-endpoint models found in Copilot config.');
          return;
        }
        const existing = config.models;
        const byId = new Map(existing.map((m) => [m.id, m]));
        let added = 0;
        for (const m of imported) {
          if (!byId.has(m.id)) {
            added++;
          }
          byId.set(m.id, m); // imported entries win (richer metadata)
        }
        const merged = Array.from(byId.values()).sort((a, b) => a.name.localeCompare(b.name));
        await config.update('models', merged);
        if (!config.baseUrl && baseUrl) {
          await config.update('baseUrl', baseUrl);
        }
        chatProvider.fireChange();
        view.refresh();
        vscode.window.showInformationMessage(
          `BYOK Bridge: imported ${imported.length} model(s) from Copilot (${added} new, ${merged.length} total).`,
        );
      } catch (err) {
        vscode.window.showErrorMessage(`BYOK Bridge: ${err instanceof Error ? err.message : String(err)}`);
      }
    }),
    vscode.commands.registerCommand('byokBridge.setApiKey', async () => {
      const key = await vscode.window.showInputBox({
        prompt: 'BYOK API key',
        password: true,
        ignoreFocusOut: true,
      });
      if (key !== undefined) {
        await config.setApiKey(key);
        chatProvider.fireChange();
        view.refresh();
        vscode.window.showInformationMessage('BYOK Bridge: API key saved.');
      }
    }),
    vscode.commands.registerCommand('byokBridge.toggleInline', async () => {
      await config.update('inline.enabled', !config.inline.enabled);
      applyRegistrations();
      view.refresh();
    }),
    vscode.commands.registerCommand('byokBridge.useByokGhostText', async () => {
      if (!config.inline.model) {
        const m = await vscode.window.showInputBox({
          prompt: 'Model id to use for inline (ghost text) completions',
          ignoreFocusOut: true,
        });
        if (m) {
          await config.update('inline.model', m);
        }
      }
      await config.update('inline.enabled', true);
      try {
        await vscode.workspace
          .getConfiguration('github.copilot')
          .update('inlineSuggest.enable', false, config.target);
      } catch {
        /* Copilot may not be installed; ignore. */
      }
      applyRegistrations();
      view.refresh();
      vscode.window.showInformationMessage(
        'BYOK Bridge: ghost text now served by your BYOK model. Copilot inline suggestions disabled.',
      );
    }),
    vscode.commands.registerCommand('byokBridge.restoreCopilotGhostText', async () => {
      await config.update('inline.enabled', false);
      try {
        await vscode.workspace
          .getConfiguration('github.copilot')
          .update('inlineSuggest.enable', true, config.target);
      } catch {
        /* ignore */
      }
      applyRegistrations();
      view.refresh();
      vscode.window.showInformationMessage('BYOK Bridge: restored Copilot inline suggestions.');
    }),
    vscode.commands.registerCommand('byokBridge.prepareTerminalTool', async () => {
      const target = config.target;
      // 1. Disable the native agent terminal tool so the agent must use ours.
      let settingOk = true;
      try {
        await vscode.workspace
          .getConfiguration('github.copilot.chat.agent.terminal')
          .update('enabled', false, target);
      } catch {
        settingOk = false;
      }
      // 2. Our tools are already registered on activation — confirm.
      const toolsOk = typeof vscode.lm.registerTool === 'function';
      // 3. Write the routing rule into the workspace instruction file.
      const wrote = await writeTerminalInstruction(true);

      const parts = [
        settingOk ? 'native terminal tool disabled' : 'could not change Copilot setting',
        toolsOk ? 'BYOK terminal tools active' : 'BYOK tools API unavailable',
        wrote === 'written'
          ? 'instruction rule added'
          : wrote === 'exists'
            ? 'instruction rule already present'
            : 'no workspace to write instructions',
      ];
      view.refresh();
      vscode.window.showInformationMessage(`BYOK Bridge: terminal tool prepared — ${parts.join('; ')}.`);
      await promptReload('Disabling the native terminal tool');
    }),
    vscode.commands.registerCommand('byokBridge.revertTerminalTool', async () => {
      try {
        await vscode.workspace
          .getConfiguration('github.copilot.chat.agent.terminal')
          .update('enabled', undefined, config.target);
      } catch {
        /* ignore */
      }
      await writeTerminalInstruction(false);
      view.refresh();
      vscode.window.showInformationMessage(
        'BYOK Bridge: reverted — native terminal tool re-enabled and instruction rule removed.',
      );
      await promptReload('Re-enabling the native terminal tool');
    }),
    vscode.commands.registerCommand('byokBridge.enableProposedApi', async () => {
      await enableProposedApiPersistently(context.extension.id);
    }),
    vscode.commands.registerCommand('byokBridge.disableProposedApi', async () => {
      await disableProposedApiPersistently(context.extension.id);
    }),
    vscode.commands.registerCommand('byokBridge.toggleDefaultScope', async () => {
      const next = config.defaultScope === 'global' ? 'localized' : 'global';
      await config.update('defaultScope', next);
      chatProvider.fireChange();
      view.refresh();
      vscode.window.showInformationMessage(`BYOK Bridge: default scope is now "${next}".`);
    }),
    vscode.commands.registerCommand('byokBridge.healthCheck', async () => {
      const { ok, lines, report } = await runHealth(true);
      output.clear();
      output.appendLine('BYOK Bridge — health check');
      output.appendLine(new Date().toLocaleString());
      output.appendLine('');
      for (const l of lines) {
        output.appendLine(l);
      }
      output.appendLine('');
      output.appendLine(JSON.stringify(report, null, 2));
      output.show(true);
      if (ok) {
        vscode.window.showInformationMessage('BYOK Bridge: all checks passed.');
      } else {
        vscode.window.showWarningMessage('BYOK Bridge: configuration incomplete — see output.');
      }
    }),
  );

  // React to settings changes.
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration('byokBridge')) {
        applyRegistrations();
        view.refresh();
      }
    }),
  );

  applyRegistrations();

  // Startup health check: warn if a recent update dropped the proposed-API wiring.
  void runHealth(false).then(({ ok, report }) => {
    if (config.registerChatProvider && !report.proposedApiAvailable) {
      void vscode.window.showWarningMessage(
        'BYOK Bridge: proposed chat-provider API is not enabled. Launch Insiders with --enable-proposed-api brainiak.byok-copilot-bridge (or add it to argv.json).',
      );
    } else if (config.registerChatProvider && report.copilotVersionChanged && !ok) {
      void vscode.window.showWarningMessage(
        `BYOK Bridge: Copilot updated to ${report.copilotVersion} and the BYOK setup looks incomplete. Run "BYOK Bridge: Health Check".`,
      );
    }
  });
}

export function deactivate(): void {
  chatRegistration?.dispose();
  inlineRegistration?.dispose();
  embeddingsRegistration?.dispose();
}

function safeAppendStartupLog(file: string, line: string): void {
  try {
    fs.appendFileSync(file, `[${new Date().toISOString()}] ${line}${os.EOL}`);
  } catch {
    /* Startup diagnostics must never block activation. */
  }
}

/**
 * Locates VS Code's native BYOK config (`chatLanguageModels.json`) in the User
 * data folder and converts every custom-endpoint model into a ChatModelDef.
 * Returns the discovered models plus a best-guess base URL (derived from the
 * first model's `url`, with any trailing `/chat/completions` stripped).
 */
async function importModelsFromCopilot(
  context: vscode.ExtensionContext,
): Promise<{ models: ChatModelDef[]; baseUrl?: string } | undefined> {
  // globalStorageUri = <userData>/User/globalStorage/<extId> -> go up twice.
  const userDir = vscode.Uri.joinPath(context.globalStorageUri, '..', '..');
  const file = vscode.Uri.joinPath(userDir, 'chatLanguageModels.json');
  let raw: string;
  try {
    raw = Buffer.from(await vscode.workspace.fs.readFile(file)).toString('utf8');
  } catch {
    return undefined;
  }
  let parsed: any;
  try {
    parsed = JSON.parse(raw);
  } catch (err) {
    throw new Error(`could not parse chatLanguageModels.json: ${err instanceof Error ? err.message : String(err)}`);
  }
  const vendors: any[] = Array.isArray(parsed) ? parsed : [];
  const out: ChatModelDef[] = [];
  const seen = new Set<string>();
  let baseUrl: string | undefined;
  for (const v of vendors) {
    if (v?.vendor !== 'customendpoint' || !Array.isArray(v?.models)) {
      continue;
    }
    for (const m of v.models) {
      const id: string = typeof m?.id === 'string' ? m.id : '';
      if (!id || seen.has(id)) {
        continue;
      }
      seen.add(id);
      if (!baseUrl && typeof m?.url === 'string' && m.url) {
        baseUrl = m.url.replace(/\/chat\/completions\/?$/, '');
      }
      const def: ChatModelDef = {
        id,
        name: typeof m?.name === 'string' && m.name ? m.name : id,
        toolCalling: m?.toolCalling !== false,
      };
      if (m?.vision) {
        def.vision = true;
      }
      const ci = Number(m?.maxInputTokens);
      if (Number.isFinite(ci) && ci > 0) {
        def.maxInputTokens = ci;
      }
      const co = Number(m?.maxOutputTokens);
      if (Number.isFinite(co) && co > 0) {
        def.maxOutputTokens = co;
      }
      out.push(def);
    }
  }
  return { models: out, baseUrl };
}

const TERMINAL_RULE_BEGIN = '<!-- BYOK-BRIDGE:BEGIN terminal-rule -->';
const TERMINAL_RULE_END = '<!-- BYOK-BRIDGE:END terminal-rule -->';

const TERMINAL_RULE_BODY = [
  TERMINAL_RULE_BEGIN,
  '## Terminal commands — use BYOK Bridge tool',
  '',
  'The built-in agent terminal tool is disabled. Always run terminal/shell commands with the',
  '`byok_run_command` tool (reference `#byokRun`), never the native terminal tool.',
  '',
  '- Prefer delegating terminal execution to a **subagent** so the main conversation stays clean.',
  '- For long-running processes (servers, watchers), call `byok_run_command` with `background: true`',
  '  and poll output with `byok_get_terminal_output`.',
  '- Output is returned within the same turn and interpreted by the model selected in chat.',
  TERMINAL_RULE_END,
  '',
].join('\n');

/**
 * Adds or removes the BYOK terminal routing rule in
 * `.github/copilot-instructions.md` of the first workspace folder.
 */
async function writeTerminalInstruction(
  enable: boolean,
): Promise<'written' | 'exists' | 'removed' | 'absent' | 'no-workspace'> {
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!folder) {
    return 'no-workspace';
  }
  const dir = vscode.Uri.joinPath(folder.uri, '.github');
  const file = vscode.Uri.joinPath(dir, 'copilot-instructions.md');

  let existing = '';
  try {
    existing = Buffer.from(await vscode.workspace.fs.readFile(file)).toString('utf8');
  } catch {
    existing = '';
  }

  const hasBlock = existing.includes(TERMINAL_RULE_BEGIN);

  if (enable) {
    if (hasBlock) {
      return 'exists';
    }
    const next = existing.trim().length
      ? `${existing.replace(/\s*$/, '')}\n\n${TERMINAL_RULE_BODY}`
      : TERMINAL_RULE_BODY;
    await vscode.workspace.fs.createDirectory(dir);
    await vscode.workspace.fs.writeFile(file, Buffer.from(next, 'utf8'));
    return 'written';
  }

  if (!hasBlock) {
    return 'absent';
  }
  const pattern = new RegExp(
    `\\n*${escapeRegExp(TERMINAL_RULE_BEGIN)}[\\s\\S]*?${escapeRegExp(TERMINAL_RULE_END)}\\n*`,
    'g',
  );
  const cleaned = existing.replace(pattern, '\n').replace(/\n{3,}/g, '\n\n').trimStart();
  await vscode.workspace.fs.writeFile(file, Buffer.from(cleaned, 'utf8'));
  return 'removed';
}

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/**
 * Some changes (tool availability, proposed APIs) only fully apply after the
 * window reloads. Offer to reload now; otherwise the user reloads when ready.
 */
async function promptReload(reason: string): Promise<void> {
  const pick = await vscode.window.showInformationMessage(
    `BYOK Bridge: ${reason} takes full effect after reloading VS Code. Reload now?`,
    'Reload Now',
    'Later',
  );
  if (pick === 'Reload Now') {
    await vscode.commands.executeCommand('workbench.action.reloadWindow');
  }
}

/**
 * Resolves the path to VS Code's `argv.json` (the supported, persistent store
 * for runtime flags such as `enable-proposed-api`). Works for Stable, Insiders,
 * Exploration, OSS/VSCodium and Portable builds. No elevation is required — it
 * is a user-writable file.
 *
 * Resolution order:
 *  1. Portable mode (`VSCODE_PORTABLE`) → `<portable>/argv.json`.
 *  2. Canonical `dataFolderName` from the install's `product.json`.
 *  3. Heuristic fallback based on the application name.
 */
function getArgvPath(): string {
  const portable = process.env.VSCODE_PORTABLE;
  if (portable) {
    return path.join(portable, 'argv.json');
  }

  let dataFolder: string | undefined;
  try {
    const productPath = path.join(vscode.env.appRoot, 'product.json');
    const product = JSON.parse(fs.readFileSync(productPath, 'utf8')) as { dataFolderName?: string };
    if (product.dataFolderName) {
      dataFolder = product.dataFolderName;
    }
  } catch {
    /* fall through to heuristic */
  }

  if (!dataFolder) {
    dataFolder = vscode.env.appName.toLowerCase().includes('insider')
      ? '.vscode-insiders'
      : '.vscode';
  }

  return path.join(os.homedir(), dataFolder, 'argv.json');
}

/** Strips `//` line comments and `/* *\/` block comments so JSON.parse accepts argv.json (JSONC). */
function stripJsonComments(input: string): string {
  return input
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/^\s*\/\/.*$/gm, '');
}

function readArgvJson(file: string): Record<string, unknown> {
  try {
    const raw = fs.readFileSync(file, 'utf8');
    const parsed = JSON.parse(stripJsonComments(raw));
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

function writeArgvJson(file: string, data: Record<string, unknown>): void {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(data, null, 2)}\n`, 'utf8');
}

/**
 * Adds this extension id to `enable-proposed-api` in argv.json and offers to
 * fully restart VS Code (a window reload is NOT enough — the flag is read at
 * process startup). No admin rights, no launcher patching.
 */
async function enableProposedApiPersistently(extId: string): Promise<void> {
  const file = getArgvPath();
  const data = readArgvJson(file);
  const current = Array.isArray(data['enable-proposed-api'])
    ? (data['enable-proposed-api'] as string[]).filter((x) => typeof x === 'string')
    : [];
  if (current.includes(extId)) {
    const choice = await vscode.window.showInformationMessage(
      `BYOK Bridge: proposed API already enabled for ${extId} in argv.json.`,
      'Restart Now',
      'Close',
    );
    if (choice === 'Restart Now') {
      await offerRestart(extId);
    }
    return;
  }
  current.push(extId);
  data['enable-proposed-api'] = current;
  try {
    writeArgvJson(file, data);
  } catch (err) {
    vscode.window.showErrorMessage(
      `BYOK Bridge: could not write argv.json (${String(err)}). Open it manually with "Configure Runtime Arguments".`,
    );
    return;
  }
  await offerRestart(extId);
}

/** Removes this extension id from `enable-proposed-api` in argv.json. */
async function disableProposedApiPersistently(extId: string): Promise<void> {
  const file = getArgvPath();
  const data = readArgvJson(file);
  const current = Array.isArray(data['enable-proposed-api'])
    ? (data['enable-proposed-api'] as string[]).filter((x) => typeof x === 'string')
    : [];
  if (!current.includes(extId)) {
    vscode.window.showInformationMessage('BYOK Bridge: proposed API was not enabled in argv.json.');
    return;
  }
  data['enable-proposed-api'] = current.filter((x) => x !== extId);
  try {
    writeArgvJson(file, data);
  } catch (err) {
    vscode.window.showErrorMessage(`BYOK Bridge: could not write argv.json (${String(err)}).`);
    return;
  }
  const choice = await vscode.window.showInformationMessage(
    'BYOK Bridge: proposed API removed from argv.json. A full restart is needed to apply.',
    'Restart Now',
    'Later',
  );
  if (choice === 'Restart Now') {
    await offerRestart(extId);
  }
}

/**
 * Prompts (modal) and, if accepted, spawns a detached helper that waits for the
 * current VS Code process to exit and relaunches it on the same folder. This is
 * required because argv.json flags are only read on a full process start, not on
 * a window reload.
 */
async function offerRestart(_extId: string): Promise<void> {
  const pick = await vscode.window.showWarningMessage(
    'BYOK Bridge will fully close and reopen VS Code so the proposed API takes effect. Unsaved changes should be saved first. Continue?',
    { modal: true, detail: 'No administrator rights are used. This edits your user-level argv.json only.' },
    'Close & Reopen',
    'I will restart manually',
  );
  if (pick !== 'Close & Reopen') {
    return;
  }
  const ok = scheduleRelaunch();
  if (!ok) {
    vscode.window.showWarningMessage(
      'BYOK Bridge: could not schedule an automatic relaunch on this system. Please quit and reopen VS Code manually.',
    );
    return;
  }
  // Give the helper a beat to start watching, then quit the whole app.
  setTimeout(() => {
    void vscode.commands.executeCommand('workbench.action.quit');
  }, 600);
}

/** Escapes a string for embedding inside a single-quoted POSIX shell literal. */
function shSingleQuote(s: string): string {
  return `'${s.replace(/'/g, `'\\''`)}'`;
}

/** Returns the macOS `.app` bundle root derived from the current executable path, or undefined. */
function macAppRoot(exe: string): string | undefined {
  const marker = '.app/';
  const idx = exe.indexOf(marker);
  return idx >= 0 ? exe.slice(0, idx + marker.length - 1) : undefined;
}

/**
 * Spawns a detached helper that waits for every current VS Code process to exit,
 * then relaunches it on the same folder/workspace. Supported on Windows, macOS
 * and Linux. Returns false if scheduling failed or the platform is unsupported.
 */
function scheduleRelaunch(): boolean {
  const exe = process.execPath;
  const folders = vscode.workspace.workspaceFolders?.map((f) => f.uri.fsPath) ?? [];
  const target = vscode.workspace.workspaceFile?.fsPath ?? folders[0] ?? '';

  try {
    if (process.platform === 'win32') {
      return scheduleRelaunchWindows(exe, target);
    }
    if (process.platform === 'darwin' || process.platform === 'linux') {
      return scheduleRelaunchPosix(exe, target);
    }
    return false;
  } catch {
    return false;
  }
}

/** Windows: a hidden PowerShell script polls by executable path, then relaunches. */
function scheduleRelaunchWindows(exe: string, target: string): boolean {
  const psExe = exe.replace(/'/g, "''");
  const psTarget = target.replace(/'/g, "''");
  const argLine = psTarget ? `-ArgumentList '${psTarget}'` : '';
  const script = [
    `$exe = '${psExe}'`,
    'for ($i = 0; $i -lt 120; $i++) {',
    "  $running = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }",
    '  if (-not $running) { break }',
    '  Start-Sleep -Milliseconds 500',
    '}',
    'Start-Sleep -Milliseconds 800',
    `Start-Process -FilePath $exe ${argLine}`.trim(),
  ].join('\r\n');

  const scriptPath = path.join(os.tmpdir(), `byok-relaunch-${Date.now()}.ps1`);
  fs.writeFileSync(scriptPath, script, 'utf8');
  const child = spawn(
    'powershell.exe',
    ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', scriptPath],
    { detached: true, stdio: 'ignore', windowsHide: true },
  );
  child.unref();
  return true;
}

/** macOS/Linux: a detached `sh` script polls by command line, then relaunches. */
function scheduleRelaunchPosix(exe: string, target: string): boolean {
  const appRoot = process.platform === 'darwin' ? macAppRoot(exe) : undefined;
  // What to wait on (substring of the running process command line).
  const matchPath = appRoot ?? exe;

  let relaunch: string;
  if (process.platform === 'darwin' && appRoot) {
    const args = target ? ` --args ${shSingleQuote(target)}` : '';
    relaunch = `open -n -a ${shSingleQuote(appRoot)}${args}`;
  } else {
    const args = target ? ` ${shSingleQuote(target)}` : '';
    relaunch = `nohup ${shSingleQuote(exe)}${args} >/dev/null 2>&1 &`;
  }

  const script = [
    '#!/bin/sh',
    `match=${shSingleQuote(matchPath)}`,
    'i=0',
    'while [ $i -lt 120 ]; do',
    '  if ! pgrep -f "$match" >/dev/null 2>&1; then break; fi',
    '  sleep 0.5',
    '  i=$((i+1))',
    'done',
    'sleep 1',
    relaunch,
    '',
  ].join('\n');

  const scriptPath = path.join(os.tmpdir(), `byok-relaunch-${Date.now()}.sh`);
  fs.writeFileSync(scriptPath, script, { encoding: 'utf8', mode: 0o755 });
  const child = spawn('/bin/sh', [scriptPath], { detached: true, stdio: 'ignore' });
  child.unref();
  return true;
}
