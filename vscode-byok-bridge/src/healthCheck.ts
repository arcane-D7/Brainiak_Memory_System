import * as vscode from 'vscode';
import { Config } from './config';
import { OpenAIClient } from './openaiClient';

export interface HealthReport {
  vscodeVersion: string;
  copilotVersion: string | undefined;
  chatRoutingEnabled: boolean;
  copilotVersionChanged: boolean;
  proposedApiAvailable: boolean;
  chatProviderRegistered: boolean;
  inlineRegistered: boolean;
  hasBaseUrl: boolean;
  hasApiKey: boolean;
  modelCount: number;
  apiReachable?: boolean;
  apiError?: string;
  checkedAt: string;
}

const LAST_COPILOT_VERSION = 'byokBridge.lastCopilotVersion';

/**
 * Read-only health monitor. Detects when a VS Code / Copilot update may have
 * dropped the proposed-API enablement or otherwise broke the BYOK wiring.
 * Does NOT modify any installed files.
 */
export class HealthCheck {
  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly config: Config,
    private readonly client: OpenAIClient,
  ) {}

  private copilotVersion(): string | undefined {
    const ext =
      vscode.extensions.getExtension('github.copilot-chat') ??
      vscode.extensions.getExtension('github.copilot');
    return ext?.packageJSON?.version;
  }

  async run(opts: {
    chatProviderRegistered: boolean;
    inlineRegistered: boolean;
    probeApi?: boolean;
  }): Promise<HealthReport> {
    const lm: any = vscode.lm as any;
    const proposedApiAvailable = typeof lm.registerLanguageModelChatProvider === 'function';
    const chatRoutingEnabled = this.config.registerChatProvider;
    const nativeProviders = await this.config.nativeProviders().catch(() => []);
    const modelCount = nativeProviders.reduce((sum, p) => sum + p.models.length, 0) || this.config.models.length;
    let hasApiKey = await this.config.hasApiKey();
    for (const p of nativeProviders) {
      if ((p.secretId && (await this.config.hasProviderKey(p.secretId))) || (!chatRoutingEnabled && p.hasKeyRef)) {
        hasApiKey = true;
      }
    }

    const copilotVersion = this.copilotVersion();
    const lastSeen = this.context.globalState.get<string>(LAST_COPILOT_VERSION);
    const copilotVersionChanged = !!lastSeen && lastSeen !== copilotVersion;
    if (copilotVersion && copilotVersion !== lastSeen) {
      await this.context.globalState.update(LAST_COPILOT_VERSION, copilotVersion);
    }

    const report: HealthReport = {
      vscodeVersion: vscode.version,
      copilotVersion,
      chatRoutingEnabled,
      copilotVersionChanged,
      proposedApiAvailable,
      chatProviderRegistered: opts.chatProviderRegistered,
      inlineRegistered: opts.inlineRegistered,
      hasBaseUrl: !!this.config.baseUrl,
      hasApiKey,
      modelCount,
      checkedAt: new Date().toISOString(),
    };

    if (opts.probeApi && report.hasBaseUrl && report.hasApiKey && report.modelCount > 0) {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 15000);
      try {
        let ok = false;
        for await (const c of this.client.streamChat(
          {
            model: this.config.models[0].id,
            messages: [{ role: 'user', content: 'ping' }],
            max_tokens: 5,
          },
          controller.signal,
        )) {
          if (c.text !== undefined) {
            ok = true;
            break;
          }
        }
        report.apiReachable = ok;
      } catch (err: any) {
        report.apiReachable = false;
        report.apiError = String(err?.message ?? err).slice(0, 200);
      } finally {
        clearTimeout(timer);
      }
    }

    return report;
  }

  summarize(r: HealthReport): { ok: boolean; lines: string[] } {
    const lines: string[] = [];
    const flag = (cond: boolean, label: string) => `${cond ? '✓' : '✗'} ${label}`;
    if (r.chatRoutingEnabled) {
      lines.push(flag(r.proposedApiAvailable, 'Proposed chat-provider API available'));
      lines.push(flag(r.chatProviderRegistered, 'BYOK chat provider registered'));
    } else {
      lines.push('✓ Chat delegated to VS Code native BYOK runtime');
    }
    lines.push(flag(r.hasBaseUrl, 'Base URL set'));
    lines.push(flag(r.hasApiKey, 'API key set'));
    lines.push(flag(r.modelCount > 0, `${r.modelCount} model(s) configured`));
    lines.push(flag(r.inlineRegistered, 'Inline completions active'));
    if (r.apiReachable !== undefined) {
      lines.push(flag(r.apiReachable, 'BYOK endpoint reachable'));
    }
    if (r.copilotVersionChanged) {
      lines.push(
        `⚠ Copilot updated to ${r.copilotVersion}. If models vanished, re-launch with --enable-proposed-api or check argv.json.`,
      );
    }
    const ok =
      (!r.chatRoutingEnabled || (r.proposedApiAvailable && r.chatProviderRegistered)) &&
      r.modelCount > 0 &&
      r.hasApiKey;
    return { ok, lines };
  }
}
