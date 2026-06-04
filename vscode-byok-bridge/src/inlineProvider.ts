import * as vscode from 'vscode';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { Config } from './config';
import { OpenAIClient } from './openaiClient';

const MAX_PREFIX = 4000;
const MAX_SUFFIX = 1000;

function now() {
  return new Date().toISOString();
}

export class ByokInlineProvider implements vscode.InlineCompletionItemProvider {
  private pending?: AbortController;
  private readonly log: vscode.OutputChannel;
  private readonly logFile: string;

  constructor(
    private readonly config: Config,
    private readonly client: OpenAIClient,
    log?: vscode.OutputChannel,
  ) {
    this.log = log ?? vscode.window.createOutputChannel('BYOK Bridge · Inline');
    this.logFile = path.join(process.env.TEMP || process.env.TMP || os.tmpdir(), 'byok-bridge-inline.log');
    this.fileLog(`[ByokInlineProvider] constructor OK, logFile=${this.logFile}`);
  }

  private fileLog(line: string) {
    try {
      fs.appendFileSync(this.logFile, `[${now()}] ${line}${os.EOL}`);
    } catch {
      /* Logging must never break extension activation or completions. */
    }
    try {
      this.log.appendLine(line);
    } catch {
      /* ignore */
    }
  }

  async provideInlineCompletionItems(
    document: vscode.TextDocument,
    position: vscode.Position,
    _context: vscode.InlineCompletionContext,
    token: vscode.CancellationToken,
  ): Promise<vscode.InlineCompletionItem[] | undefined> {
    const inline = this.config.inline;
    this.fileLog('[triggered] position=' + position.line + ':' + position.character);
    if (!inline.enabled || !inline.model || !this.config.baseUrl) {
      this.fileLog(`[skip] enabled=${inline.enabled} model=${inline.model || '(none)'} baseUrl=${this.config.baseUrl ? 'set' : 'empty'}`);
      return undefined;
    }
    if (!(await this.config.hasApiKey())) {
      this.fileLog('[skip] no API key');
      return undefined;
    }

    // Debounce.
    await delay(inline.debounceMs);
    if (token.isCancellationRequested) {
      return undefined;
    }

    this.pending?.abort();
    const controller = new AbortController();
    this.pending = controller;
    token.onCancellationRequested(() => controller.abort());

    const fullStart = new vscode.Position(0, 0);
    const prefixRange = new vscode.Range(fullStart, position);
    let prefix = document.getText(prefixRange);
    if (prefix.length > MAX_PREFIX) {
      prefix = prefix.slice(prefix.length - MAX_PREFIX);
    }

    const lastLine = document.lineCount - 1;
    const docEnd = document.lineAt(lastLine).range.end;
    let suffix = document.getText(new vscode.Range(position, docEnd));
    if (suffix.length > MAX_SUFFIX) {
      suffix = suffix.slice(0, MAX_SUFFIX);
    }

    try {
      const t0 = Date.now();
      const text = await this.client.complete(
        inline.model,
        prefix,
        suffix,
        inline.maxTokens,
        inline.mode,
        controller.signal,
      );
      if (!text || token.isCancellationRequested) {
        this.fileLog(`[empty] model=${inline.model} ${Date.now() - t0}ms`);
        return undefined;
      }
      this.fileLog(`[hit] model=${inline.model} ${Date.now() - t0}ms ${text.length}ch`);
      return [new vscode.InlineCompletionItem(text, new vscode.Range(position, position))];
    } catch (err) {
      if (!controller.signal.aborted) {
        console.error('[BYOK Bridge] inline completion error:', err);
        this.fileLog(`[error] ${err instanceof Error ? err.message : String(err)}`);
      }
      return undefined;
    }
  }
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
